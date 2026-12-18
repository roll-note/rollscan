//! The icons the window draws: the components' own, and the Lucide icons named here.
//! A new icon is used with `Icon::new(gpui_kit::assets::IconName::Name)` once its name is
//! in this list (it shows blank otherwise).
use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    Extra,
    [
        Camera,
        Check,
        ChevronDown,
        ChevronFirst,
        ChevronLast,
        ChevronLeft,
        ChevronRight,
        ChevronUp,
        ChevronsLeft,
        ChevronsRight,
        CircleAlert,
        CircleDot,
        CircleX,
        Columns2,
        Contrast,
        Copy,
        Crop,
        Crosshair,
        Download,
        ExternalLink,
        Film,
        Folder,
        FolderOpen,
        Grid3x3,
        Hand,
        Info,
        Keyboard,
        LoaderCircle,
        Maximize,
        Minimize,
        Minus,
        Moon,
        Play,
        Plus,
        Power,
        RefreshCw,
        RotateCcw,
        RotateCw,
        Save,
        ScanLine,
        SlidersHorizontal,
        Square,
        Sun,
        Target,
        TriangleAlert,
        Undo2,
        Upload,
        Usb,
        X,
    ]
);

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Extra.load(path)? {
            Some(found) => Ok(Some(found)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names = gpui_kit::assets::Assets.list(path)?;
        names.extend(Extra.list(path)?);
        names.sort();
        names.dedup();
        Ok(names)
    }
}
