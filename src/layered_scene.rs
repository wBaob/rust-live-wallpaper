use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

const MAX_IMAGE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PROJECT_BYTES: u64 = 32768;
static COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerDescriptor {
    version: u64,
    title: String,
    source: String,
    assets: Vec<String>,
}

pub struct Scene {
    base: PathBuf,
    overlay: PathBuf,
    pub opacity: u8,
    pub effect: Effect,
    pub fits: Fits,
    output_parent: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fit {
    Cover,
    Contain,
    Stretch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fits {
    pub base: Fit,
    pub overlay: Fit,
}

impl Fit {
    pub fn from_index(index: isize) -> Option<Self> {
        match index {
            0 => Some(Self::Cover),
            1 => Some(Self::Contain),
            2 => Some(Self::Stretch),
            _ => None,
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Cover => 0,
            Self::Contain => 1,
            Self::Stretch => 2,
        }
    }
    fn css(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Stretch => "fill",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Still,
    FadePulse,
    FadePulseFast,
    FadePulseSlow,
}

impl Effect {
    pub fn from_index(index: isize) -> Option<Self> {
        match index {
            0 => Some(Self::Still),
            1 => Some(Self::FadePulse),
            2 => Some(Self::FadePulseFast),
            3 => Some(Self::FadePulseSlow),
            _ => None,
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Still => 0,
            Self::FadePulse => 1,
            Self::FadePulseFast => 2,
            Self::FadePulseSlow => 3,
        }
    }
}

fn render_html(
    base_name: &str,
    overlay_name: &str,
    opacity: u8,
    effect: Effect,
    fits: Fits,
) -> String {
    let fit = fits.base.css();
    let overlay_fit = if fits.overlay == fits.base {
        String::new()
    } else {
        format!(";object-fit:{}", fits.overlay.css())
    };
    let seconds = match effect {
        Effect::Still => None,
        Effect::FadePulse => Some(4),
        Effect::FadePulseFast => Some(2),
        Effect::FadePulseSlow => Some(8),
    };
    let (animation, keyframes) = match seconds {
        None => (String::new(), String::new()),
        Some(seconds) => (
            format!(";animation:rlwp-fade {seconds}s ease-in-out infinite"),
            format!("@keyframes rlwp-fade{{0%,100%{{opacity:{opacity}%}}50%{{opacity:0}}}}"),
        ),
    };
    format!("<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#000}}img{{position:absolute;top:0;left:0;width:100%;height:100%;object-fit:{fit}}}.overlay{{opacity:{opacity}%{overlay_fit}{animation}}}{keyframes}</style></head><body><img src=\"{base_name}\" alt=\"\"><img class=\"overlay\" src=\"{overlay_name}\" alt=\"\"></body></html>\n")
}

fn inside_file(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let resolved = path
        .canonicalize()
        .map_err(|error| format!("Could not open scene file: {error}"))?;
    if !resolved.starts_with(root) || !resolved.is_file() {
        return Err("Scene files must be regular files inside the scene folder.".into());
    }
    Ok(resolved)
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_PROJECT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Could not read scene file: {error}"))?;
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Scene descriptor or HTML is too large.".into());
    }
    Ok(bytes)
}

/// Read only scenes produced by this builder without accepting custom HTML.
pub fn read_scene(project: &Path) -> Result<Scene, String> {
    if !project.is_absolute()
        || !project
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("rlwp"))
    {
        return Err("Select a layered .rlwp project first.".into());
    }
    let folder = project.parent().ok_or("Scene folder is unavailable.")?;
    let root = folder
        .canonicalize()
        .map_err(|error| format!("Could not open scene folder: {error}"))?;
    let descriptor: LayerDescriptor =
        serde_json::from_slice(&read_bounded(&inside_file(&root, project)?)?)
            .map_err(|_| "This is not an unmodified layered scene project.")?;
    if descriptor.version != 2
        || descriptor.title != "Layered scene"
        || descriptor.source != "scene.html"
        || descriptor.assets.len() != 2
    {
        return Err("This is not an unmodified layered scene project.".into());
    }
    let base_name = &descriptor.assets[0];
    let overlay_name = &descriptor.assets[1];
    for (name, prefix) in [(base_name, "base"), (overlay_name, "overlay")] {
        let extension = image_extension(Path::new(name))
            .map_err(|_| "This is not an unmodified layered scene project.")?;
        if *name != format!("{prefix}.{extension}") {
            return Err("This is not an unmodified layered scene project.".into());
        }
    }
    let html = read_bounded(&inside_file(&root, &root.join("scene.html"))?)?;
    let opacity = std::str::from_utf8(&html)
        .ok()
        .and_then(|s| s.split_once(".overlay{opacity:"))
        .and_then(|(_, s)| s.split_once('%'))
        .and_then(|(s, _)| s.parse::<u8>().ok())
        .filter(|&opacity| opacity <= 100)
        .ok_or("Scene HTML was changed; it cannot be edited with these controls.")?;
    let (effect, fits) = [Fit::Cover, Fit::Contain, Fit::Stretch]
        .into_iter()
        .flat_map(|base| {
            [Fit::Cover, Fit::Contain, Fit::Stretch]
                .into_iter()
                .flat_map(move |overlay| {
                    [
                        Effect::Still,
                        Effect::FadePulse,
                        Effect::FadePulseFast,
                        Effect::FadePulseSlow,
                    ]
                    .into_iter()
                    .map(move |effect| (effect, Fits { base, overlay }))
                })
        })
        .find(|&(effect, fits)| {
            render_html(base_name, overlay_name, opacity, effect, fits).as_bytes() == html
        })
        .ok_or("Scene HTML was changed; it cannot be edited with these controls.")?;
    let base = inside_file(&root, &root.join(base_name))?;
    let overlay = inside_file(&root, &root.join(overlay_name))?;
    let output_parent = root
        .parent()
        .ok_or("Scene needs a parent folder for the edited copy.")?
        .to_path_buf();
    Ok(Scene {
        base,
        overlay,
        opacity,
        effect,
        fits,
        output_parent,
    })
}

/// Save a new sibling scene without changing the selected project.
pub fn copy_with_opacity(project: &Path, opacity: u8) -> Result<PathBuf, String> {
    let scene = read_scene(project)?;
    create_in_parent_with_effect(
        &scene.output_parent,
        &scene.base,
        &scene.overlay,
        opacity,
        (scene.effect, scene.fits),
        (false, false),
    )
}

/// Save a scene copy with a new top-layer effect, preserving its opacity.
pub fn copy_with_effect(project: &Path, effect: Effect) -> Result<PathBuf, String> {
    let scene = read_scene(project)?;
    create_in_parent_with_effect(
        &scene.output_parent,
        &scene.base,
        &scene.overlay,
        scene.opacity,
        (effect, scene.fits),
        (false, false),
    )
}

/// Save the opacity and animation together without changing the selected scene.
pub fn copy_with_settings(
    project: &Path,
    opacity: u8,
    effect: Effect,
    fits: Fits,
) -> Result<PathBuf, String> {
    let scene = read_scene(project)?;
    create_in_parent_with_effect(
        &scene.output_parent,
        &scene.base,
        &scene.overlay,
        opacity,
        (effect, fits),
        (false, false),
    )
}

#[derive(Clone, Copy)]
pub enum Layer {
    Base,
    Overlay,
}

/// Replace one image in a new sibling scene, keeping the existing opacity.
pub fn copy_with_replacement(
    project: &Path,
    replacement: &Path,
    layer: Layer,
) -> Result<PathBuf, String> {
    if !replacement.is_absolute() {
        return Err("Choose an absolute image path.".into());
    }
    let scene = read_scene(project)?;
    let (base, overlay) = match layer {
        Layer::Base => (replacement, scene.overlay.as_path()),
        Layer::Overlay => (scene.base.as_path(), replacement),
    };
    create_in_parent_with_effect(
        &scene.output_parent,
        base,
        overlay,
        scene.opacity,
        (scene.effect, scene.fits),
        (
            matches!(layer, Layer::Base),
            matches!(layer, Layer::Overlay),
        ),
    )
}

/// Exchange the images in a new scene; opacity remains on the top layer.
pub fn copy_with_swapped_layers(project: &Path) -> Result<PathBuf, String> {
    let scene = read_scene(project)?;
    create_in_parent_with_effect(
        &scene.output_parent,
        &scene.overlay,
        &scene.base,
        scene.opacity,
        (scene.effect, scene.fits),
        (false, false),
    )
}

struct Stage {
    root: PathBuf,
    files: Vec<PathBuf>,
    published: bool,
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.published {
            for file in &self.files {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(&self.root);
        }
    }
}

impl Stage {
    fn create(parent: &Path) -> io::Result<Self> {
        for _ in 0..32 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = parent.join(format!(".rlwp-scene-{}-{n}.tmp", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    return Ok(Self {
                        root,
                        files: Vec::new(),
                        published: false,
                    })
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(
            "could not reserve a temporary scene folder",
        ))
    }

    fn create_file(&mut self, name: &str) -> io::Result<File> {
        let path = self.root.join(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        self.files.push(path);
        Ok(file)
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.create_file(name)?;
        file.write_all(bytes)?;
        file.sync_all()
    }
}

pub fn image_extension(path: &Path) -> Result<String, String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .ok_or("Image needs a supported filename extension.")?
        .to_ascii_lowercase();
    if !matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    ) {
        return Err("Images must use PNG, JPEG, GIF, WebP, or BMP filenames.".into());
    }
    Ok(extension)
}

fn copy_image(stage: &mut Stage, source: &Path, name: &str, validate: bool) -> Result<(), String> {
    let mut input = File::open(source).map_err(|error| format!("Could not open image: {error}"))?;
    let before = input
        .metadata()
        .map_err(|error| format!("Could not inspect image: {error}"))?;
    if !before.is_file() || before.len() > MAX_IMAGE_BYTES {
        return Err("Each image must be a regular file no larger than 256 MiB.".into());
    }
    let mut output = stage
        .create_file(name)
        .map_err(|error| format!("Could not create scene image: {error}"))?;
    let copied = io::copy(&mut (&mut input).take(MAX_IMAGE_BYTES + 1), &mut output)
        .map_err(|error| format!("Could not copy image: {error}"))?;
    let after = input
        .metadata()
        .map_err(|error| format!("Could not recheck image: {error}"))?;
    if copied != before.len()
        || after.len() != before.len()
        || after.modified().ok() != before.modified().ok()
    {
        return Err("An image changed while it was being copied; try again.".into());
    }
    output
        .sync_all()
        .map_err(|error| format!("Could not finish scene image: {error}"))?;
    drop(output);
    if validate {
        validate_image(&stage.root.join(name))?;
    }
    Ok(())
}

fn validate_image(path: &Path) -> Result<(), String> {
    let format = match image_extension(path)?.as_str() {
        "png" => image::ImageFormat::Png,
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "gif" => image::ImageFormat::Gif,
        "webp" => image::ImageFormat::WebP,
        "bmp" => image::ImageFormat::Bmp,
        _ => unreachable!(),
    };
    let file =
        File::open(path).map_err(|error| format!("Could not inspect copied image: {error}"))?;
    let mut reader = image::ImageReader::with_format(BufReader::new(file), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|error| format!("Image could not be decoded within the scene limits: {error}"))?;
    Ok(())
}

#[allow(dead_code)] // The command-line builder calls this entry point.
pub fn create(
    destination: &Path,
    base: &Path,
    overlay: &Path,
    opacity: u8,
) -> Result<PathBuf, String> {
    create_with_effect(
        destination,
        base,
        overlay,
        opacity,
        (
            Effect::Still,
            Fits {
                base: Fit::Cover,
                overlay: Fit::Cover,
            },
        ),
        (true, true),
    )
}

fn create_with_effect(
    destination: &Path,
    base: &Path,
    overlay: &Path,
    opacity: u8,
    settings: (Effect, Fits),
    validate: (bool, bool),
) -> Result<PathBuf, String> {
    if opacity > 100 {
        return Err("Overlay opacity must be between 0 and 100.".into());
    }
    if !destination.is_absolute() || !base.is_absolute() || !overlay.is_absolute() {
        return Err("Scene and image paths must be absolute.".into());
    }
    let parent = destination
        .parent()
        .ok_or("Scene destination needs a parent folder.")?;
    let parent = parent
        .canonicalize()
        .map_err(|error| format!("Could not open destination folder: {error}"))?;
    let name = destination
        .file_name()
        .ok_or("Scene destination needs a folder name.")?;
    let destination = parent.join(name);
    let base_name = format!("base.{}", image_extension(base)?);
    let overlay_name = format!("overlay.{}", image_extension(overlay)?);
    let mut stage =
        Stage::create(&parent).map_err(|error| format!("Could not prepare scene: {error}"))?;
    copy_image(&mut stage, base, &base_name, validate.0)?;
    copy_image(&mut stage, overlay, &overlay_name, validate.1)?;
    let html = render_html(&base_name, &overlay_name, opacity, settings.0, settings.1);
    stage
        .write("scene.html", html.as_bytes())
        .map_err(|error| format!("Could not write scene: {error}"))?;
    let descriptor = serde_json::to_vec_pretty(&serde_json::json!({"version":2,"title":"Layered scene","source":"scene.html","assets":[base_name,overlay_name]}))
        .map_err(|error| format!("Could not encode project: {error}"))?;
    stage
        .write("project.rlwp", &descriptor)
        .map_err(|error| format!("Could not write project: {error}"))?;
    let from: Vec<u16> = stage
        .root
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let to: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(format!(
            "Could not publish scene; destination must not already exist: {}",
            io::Error::last_os_error()
        ));
    }
    stage.published = true;
    Ok(destination.join("project.rlwp"))
}

/// Create a numbered scene in an existing parent without replacing another folder.
pub fn create_in_parent(
    parent: &Path,
    base: &Path,
    overlay: &Path,
    opacity: u8,
) -> Result<PathBuf, String> {
    create_in_parent_with_effect(
        parent,
        base,
        overlay,
        opacity,
        (
            Effect::Still,
            Fits {
                base: Fit::Cover,
                overlay: Fit::Cover,
            },
        ),
        (true, true),
    )
}

fn create_in_parent_with_effect(
    parent: &Path,
    base: &Path,
    overlay: &Path,
    opacity: u8,
    settings: (Effect, Fits),
    validate: (bool, bool),
) -> Result<PathBuf, String> {
    if !parent.is_absolute() {
        return Err("Choose an absolute destination folder.".into());
    }
    for number in 1..=256 {
        let destination = parent.join(format!("Layered scene {number}"));
        match destination.try_exists() {
            Ok(true) => continue,
            Ok(false) => {
                return create_with_effect(&destination, base, overlay, opacity, settings, validate)
            }
            Err(error) => return Err(format!("Could not check destination: {error}")),
        }
    }
    Err("Could not find a free layered scene folder name.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        let number = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "layered-scene-test-{}-{number}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    fn write_image(path: &Path, color: [u8; 3]) {
        image::RgbImage::from_pixel(2, 2, image::Rgb(color))
            .save(path)
            .unwrap();
    }

    #[test]
    fn creates_a_portable_project_without_touching_inputs() {
        let root = fixture();
        let base = root.join("base input.PNG");
        let overlay = root.join("overlay input.gif");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        let base_bytes = fs::read(&base).unwrap();
        let overlay_bytes = fs::read(&overlay).unwrap();
        let project = create(&root.join("new scene"), &base, &overlay, 42).unwrap();
        let folder = project.parent().unwrap();
        let descriptor: serde_json::Value =
            serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
        assert_eq!(
            descriptor,
            serde_json::json!({"version":2,"title":"Layered scene","source":"scene.html","assets":["base.png","overlay.gif"]})
        );
        let html = fs::read_to_string(folder.join("scene.html")).unwrap();
        assert!(html.contains("opacity:42%"));
        assert!(html.contains("src=\"base.png\""));
        assert!(html.contains("src=\"overlay.gif\""));
        assert_eq!(fs::read(folder.join("base.png")).unwrap(), base_bytes);
        assert_eq!(fs::read(folder.join("overlay.gif")).unwrap(), overlay_bytes);
        assert_eq!(fs::read(&base).unwrap(), base_bytes);
        assert_eq!(fs::read(&overlay).unwrap(), overlay_bytes);
        assert!(create(&root.join("new scene"), &base, &overlay, 10).is_err());
        assert_eq!(
            fs::read(&project).unwrap(),
            serde_json::to_vec_pretty(&descriptor).unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_bad_inputs_without_leaving_a_scene() {
        let root = fixture();
        let base = root.join("base.png");
        let missing = root.join("missing.png");
        write_image(&base, [255, 0, 0]);
        let output = root.join("scene");
        assert!(create(&output, &base, &missing, 50).is_err());
        assert!(create(&output, &base, &base, 101).is_err());
        assert!(create(&output, &base, &root.join("bad.html"), 50).is_err());
        assert!(!output.exists());
        let names: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_corrupt_and_mislabeled_new_images_without_publishing() {
        let root = fixture();
        let good = root.join("good.png");
        let corrupt = root.join("corrupt.png");
        let mislabeled = root.join("wrong.jpg");
        write_image(&good, [255, 0, 0]);
        fs::write(&corrupt, b"not an image").unwrap();
        fs::copy(&good, &mislabeled).unwrap();
        for input in [&corrupt, &mislabeled] {
            let error = create(&root.join("failed"), &good, input, 50).unwrap_err();
            assert!(error.contains("could not be decoded"));
            assert!(!root.join("failed").exists());
        }
        let source = create_in_parent(&root, &good, &good, 50).unwrap();
        let before = fs::read(&source).unwrap();
        assert!(copy_with_replacement(&source, &corrupt, Layer::Base).is_err());
        assert!(!root.join("Layered scene 2").exists());
        assert_eq!(fs::read(&source).unwrap(), before);
        assert!(fs::read_dir(&root).unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".rlwp-scene-")));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn accepts_each_supported_still_format() {
        let root = fixture();
        for extension in ["png", "jpg", "jpeg", "gif", "webp", "bmp"] {
            let image = root.join(format!("input.{extension}"));
            write_image(&image, [30, 50, 70]);
            let project =
                create(&root.join(format!("scene-{extension}")), &image, &image, 50).unwrap();
            assert_eq!(read_scene(&project).unwrap().opacity, 50);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn accepts_animated_gif_and_preserves_original_bytes() {
        let root = fixture();
        let path = root.join("animated.gif");
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(File::create(&path).unwrap());
            for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
                let frame =
                    image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba(color)));
                encoder.encode_frame(frame).unwrap();
            }
        }
        let project = create(&root.join("scene"), &path, &path, 50).unwrap();
        assert_eq!(
            fs::read(project.parent().unwrap().join("overlay.gif")).unwrap(),
            fs::read(&path).unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_dimensions_above_decoder_limit() {
        let root = fixture();
        let image = root.join("wide.png");
        image::RgbImage::new(16385, 1).save(&image).unwrap();
        assert!(create(&root.join("scene"), &image, &image, 50).is_err());
        assert!(!root.join("scene").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn numbered_scene_keeps_existing_folder_and_uses_next_name() {
        let root = fixture();
        let base = root.join("base.png");
        let overlay = root.join("overlay.png");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        let existing = root.join("Layered scene 1");
        fs::create_dir(&existing).unwrap();
        fs::write(existing.join("keep.txt"), b"keep").unwrap();
        let created = create_in_parent(&root, &base, &overlay, 50).unwrap();
        assert_eq!(
            created,
            root.join("Layered scene 2")
                .canonicalize()
                .unwrap()
                .join("project.rlwp")
        );
        assert_eq!(fs::read(existing.join("keep.txt")).unwrap(), b"keep");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn edits_existing_generated_scene_without_modifying_it() {
        let root = fixture();
        let base = root.join("input.png");
        let overlay = root.join("overlay.gif");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        let original = create_in_parent(&root, &base, &overlay, 35).unwrap();
        let html_path = original.parent().unwrap().join("scene.html");
        let before_project = fs::read(&original).unwrap();
        let before_html = fs::read(&html_path).unwrap();
        assert_eq!(read_scene(&original).unwrap().opacity, 35);
        let edited = copy_with_opacity(&original, 75).unwrap();
        assert_ne!(edited, original);
        assert_eq!(read_scene(&edited).unwrap().opacity, 75);
        assert_eq!(fs::read(&original).unwrap(), before_project);
        assert_eq!(fs::read(&html_path).unwrap(), before_html);
        assert_eq!(
            fs::read(edited.parent().unwrap().join("base.png")).unwrap(),
            fs::read(&base).unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_modified_html_and_unsafe_or_extra_assets() {
        let root = fixture();
        let input = root.join("input.png");
        write_image(&input, [255, 0, 0]);
        let project = create_in_parent(&root, &input, &input, 50).unwrap();
        let folder = project.parent().unwrap();
        let html = folder.join("scene.html");
        let original_html = fs::read(&html).unwrap();
        fs::write(&html, b"<script>changed</script>").unwrap();
        assert!(copy_with_opacity(&project, 20).is_err());
        fs::write(&html, original_html).unwrap();
        fs::write(&project, br#"{"version":2,"title":"Layered scene","source":"scene.html","assets":["../outside.png","overlay.png"]}"#).unwrap();
        assert!(read_scene(&project).is_err());
        fs::write(&project, br#"{"version":2,"title":"Layered scene","source":"scene.html","assets":["base.png","overlay.png","extra.txt"]}"#).unwrap();
        assert!(read_scene(&project).is_err());
        assert!(!root.join("Layered scene 2").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_scene_created_by_the_original_layer_builder() {
        let root = fixture();
        let folder = root.join("old scene");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("base.png"), b"base").unwrap();
        fs::write(folder.join("overlay.gif"), b"overlay").unwrap();
        fs::write(folder.join("project.rlwp"), br#"{"version":2,"title":"Layered scene","source":"scene.html","assets":["base.png","overlay.gif"]}"#).unwrap();
        fs::write(folder.join("scene.html"), concat!(
            "<!doctype html>\n",
            "<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">",
            "<style>html,body{margin:0;width:100%;height:100%;overflow:hidden;background:#000}",
            "img{position:absolute;top:0;left:0;width:100%;height:100%;object-fit:cover}",
            ".overlay{opacity:37%}</style></head><body><img src=\"base.png\" alt=\"\">",
            "<img class=\"overlay\" src=\"overlay.gif\" alt=\"\"></body></html>\n"
        )).unwrap();
        let project = folder.join("project.rlwp");
        assert_eq!(read_scene(&project).unwrap().opacity, 37);
        let edited = copy_with_opacity(&project, 80).unwrap();
        assert_eq!(read_scene(&edited).unwrap().opacity, 80);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replaces_each_layer_in_a_copy_without_changing_original_or_opacity() {
        let root = fixture();
        let base = root.join("first.png");
        let overlay = root.join("second.gif");
        let replacement = root.join("new.jpg");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        write_image(&replacement, [0, 255, 0]);
        let original = create_in_parent(&root, &base, &overlay, 37).unwrap();
        let original_html = fs::read(original.parent().unwrap().join("scene.html")).unwrap();
        let new_base = copy_with_replacement(&original, &replacement, Layer::Base).unwrap();
        let folder = new_base.parent().unwrap();
        assert_eq!(
            fs::read(folder.join("base.jpg")).unwrap(),
            fs::read(&replacement).unwrap()
        );
        assert_eq!(
            fs::read(folder.join("overlay.gif")).unwrap(),
            fs::read(&overlay).unwrap()
        );
        assert_eq!(read_scene(&new_base).unwrap().opacity, 37);
        let new_overlay = copy_with_replacement(&original, &replacement, Layer::Overlay).unwrap();
        let folder = new_overlay.parent().unwrap();
        assert_eq!(
            fs::read(folder.join("base.png")).unwrap(),
            fs::read(&base).unwrap()
        );
        assert_eq!(
            fs::read(folder.join("overlay.jpg")).unwrap(),
            fs::read(&replacement).unwrap()
        );
        assert_eq!(read_scene(&new_overlay).unwrap().opacity, 37);
        assert_eq!(
            fs::read(original.parent().unwrap().join("scene.html")).unwrap(),
            original_html
        );
        assert!(!fs::read(&replacement).unwrap().is_empty());
        assert!(
            copy_with_replacement(&original, &root.join("missing.png"), Layer::Overlay).is_err()
        );
        assert!(!root.join("Layered scene 4").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn swaps_layers_in_a_copy_and_keeps_the_top_opacity() {
        let root = fixture();
        let base = root.join("first.png");
        let overlay = root.join("second.gif");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        let original = create_in_parent(&root, &base, &overlay, 37).unwrap();
        let original_html = fs::read(original.parent().unwrap().join("scene.html")).unwrap();
        let swapped = copy_with_swapped_layers(&original).unwrap();
        let folder = swapped.parent().unwrap();
        assert_eq!(
            fs::read(folder.join("base.gif")).unwrap(),
            fs::read(&overlay).unwrap()
        );
        assert_eq!(
            fs::read(folder.join("overlay.png")).unwrap(),
            fs::read(&base).unwrap()
        );
        assert_eq!(read_scene(&swapped).unwrap().opacity, 37);
        assert_eq!(
            fs::read(original.parent().unwrap().join("scene.html")).unwrap(),
            original_html
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fade_effect_survives_opacity_replacement_and_swap_without_changing_original() {
        let root = fixture();
        let base = root.join("first.png");
        let overlay = root.join("second.gif");
        let replacement = root.join("replacement.jpg");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        write_image(&replacement, [0, 255, 0]);
        let original = create_in_parent(&root, &base, &overlay, 60).unwrap();
        assert_eq!(read_scene(&original).unwrap().effect, Effect::Still);
        let animated = copy_with_effect(&original, Effect::FadePulse).unwrap();
        let scene = read_scene(&animated).unwrap();
        assert_eq!((scene.opacity, scene.effect), (60, Effect::FadePulse));
        let html = fs::read_to_string(animated.parent().unwrap().join("scene.html")).unwrap();
        assert!(html.contains("animation:rlwp-fade 4s ease-in-out infinite"));
        let edited = copy_with_opacity(&animated, 25).unwrap();
        let replaced = copy_with_replacement(&edited, &replacement, Layer::Overlay).unwrap();
        let swapped = copy_with_swapped_layers(&replaced).unwrap();
        for path in [&edited, &replaced, &swapped] {
            let scene = read_scene(path).unwrap();
            assert_eq!((scene.opacity, scene.effect), (25, Effect::FadePulse));
        }
        let restored = copy_with_effect(&swapped, Effect::Still).unwrap();
        assert_eq!(read_scene(&restored).unwrap().effect, Effect::Still);
        assert_eq!(read_scene(&original).unwrap().effect, Effect::Still);
        assert_eq!(Effect::from_index(0), Some(Effect::Still));
        assert_eq!(Effect::from_index(1), Some(Effect::FadePulse));
        assert_eq!(Effect::from_index(-1), None);
        assert_eq!(Effect::from_index(4), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fade_speeds_round_trip_and_survive_scene_edits() {
        let root = fixture();
        let base = root.join("base.png");
        let overlay = root.join("overlay.png");
        write_image(&base, [255, 0, 0]);
        write_image(&overlay, [0, 0, 255]);
        let source = create_in_parent(&root, &base, &overlay, 35).unwrap();
        for (effect, seconds, index) in [
            (Effect::FadePulse, 4, 1),
            (Effect::FadePulseFast, 2, 2),
            (Effect::FadePulseSlow, 8, 3),
        ] {
            assert_eq!(Effect::from_index(index), Some(effect));
            assert_eq!(effect.index(), index as usize);
            let animated = copy_with_effect(&source, effect).unwrap();
            let html = fs::read_to_string(animated.parent().unwrap().join("scene.html")).unwrap();
            assert!(html.contains(&format!(
                "animation:rlwp-fade {seconds}s ease-in-out infinite"
            )));
            let scene = read_scene(&animated).unwrap();
            assert_eq!((scene.opacity, scene.effect), (35, effect));
            let changed = copy_with_opacity(&animated, 73).unwrap();
            let swapped = copy_with_swapped_layers(&changed).unwrap();
            let replaced = copy_with_replacement(&swapped, &base, Layer::Overlay).unwrap();
            let scene = read_scene(&replaced).unwrap();
            assert_eq!((scene.opacity, scene.effect), (73, effect));
        }
        assert_eq!(read_scene(&source).unwrap().effect, Effect::Still);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saves_opacity_and_animation_together_without_changing_source() {
        let root = fixture();
        let image = root.join("image.png");
        write_image(&image, [20, 40, 60]);
        let original = create_in_parent(&root, &image, &image, 35).unwrap();
        let html = original.parent().unwrap().join("scene.html");
        let before = fs::read(&html).unwrap();
        let copy = copy_with_settings(
            &original,
            82,
            Effect::FadePulseSlow,
            Fits {
                base: Fit::Contain,
                overlay: Fit::Contain,
            },
        )
        .unwrap();
        let scene = read_scene(&copy).unwrap();
        assert_eq!((scene.opacity, scene.effect), (82, Effect::FadePulseSlow));
        assert_eq!(fs::read(&html).unwrap(), before);
        assert_eq!(
            scene.fits,
            Fits {
                base: Fit::Contain,
                overlay: Fit::Contain
            }
        );
        assert!(copy_with_settings(
            &original,
            101,
            Effect::Still,
            Fits {
                base: Fit::Cover,
                overlay: Fit::Cover
            }
        )
        .is_err());
        assert!(!root.join("Layered scene 3").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn image_fit_round_trips_and_is_preserved_by_other_edits() {
        let root = fixture();
        let image = root.join("image.png");
        write_image(&image, [40, 60, 80]);
        let source = create_in_parent(&root, &image, &image, 35).unwrap();
        assert_eq!(
            read_scene(&source).unwrap().fits,
            Fits {
                base: Fit::Cover,
                overlay: Fit::Cover
            }
        );
        for (fit, css, index) in [
            (Fit::Cover, "cover", 0),
            (Fit::Contain, "contain", 1),
            (Fit::Stretch, "fill", 2),
        ] {
            assert_eq!(Fit::from_index(index), Some(fit));
            assert_eq!(fit.index(), index as usize);
            let saved = copy_with_settings(
                &source,
                62,
                Effect::FadePulse,
                Fits {
                    base: fit,
                    overlay: fit,
                },
            )
            .unwrap();
            let html = fs::read_to_string(saved.parent().unwrap().join("scene.html")).unwrap();
            assert!(html.contains(&format!("object-fit:{css}")));
            let changed = copy_with_opacity(&saved, 80).unwrap();
            let changed = copy_with_effect(&changed, Effect::Still).unwrap();
            let changed = copy_with_swapped_layers(&changed).unwrap();
            let changed = copy_with_replacement(&changed, &image, Layer::Overlay).unwrap();
            let scene = read_scene(&changed).unwrap();
            assert_eq!(
                (scene.opacity, scene.effect, scene.fits),
                (
                    80,
                    Effect::Still,
                    Fits {
                        base: fit,
                        overlay: fit
                    }
                )
            );
        }
        assert_eq!(Fit::from_index(3), None);
        assert_eq!(Fit::from_index(-1), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn independent_layer_fits_round_trip_and_remain_at_layer_positions() {
        let root = fixture();
        let image = root.join("image.png");
        write_image(&image, [10, 20, 30]);
        let source = create_in_parent(&root, &image, &image, 35).unwrap();
        for base in [Fit::Cover, Fit::Contain, Fit::Stretch] {
            for overlay in [Fit::Cover, Fit::Contain, Fit::Stretch] {
                let fits = Fits { base, overlay };
                let copy = copy_with_settings(&source, 27, Effect::FadePulseFast, fits).unwrap();
                let scene = read_scene(&copy).unwrap();
                assert_eq!(
                    (scene.opacity, scene.effect, scene.fits),
                    (27, Effect::FadePulseFast, fits)
                );
                let swapped = copy_with_swapped_layers(&copy).unwrap();
                assert_eq!(read_scene(&swapped).unwrap().fits, fits);
                let changed = copy_with_opacity(&swapped, 44).unwrap();
                assert_eq!(read_scene(&changed).unwrap().fits, fits);
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
}
