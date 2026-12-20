use std::borrow::Cow;

use gpui_kit::{
    AssetSource, Result, SharedString,
    assets::{Assets, icon_assets},
};

use crate::logo;

// Icons we use that the toolkit does not embed by default.
icon_assets!(
    ExtraIcons,
    [
        ClockArrowLeft,
        FileDown,
        FilePlus,
        FolderPlus,
        GitBranch,
        Hammer,
        MessageSquareText,
        Users,
        X
    ]
);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            logo::BODY => return Ok(Some(include_bytes!("../icon/logo-body.svg").into())),
            logo::LEG => return Ok(Some(include_bytes!("../icon/logo-leg.svg").into())),
            _ => {}
        }
        match ExtraIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = ExtraIcons.list(path)?;
        paths.extend(Assets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::assets::IconName;

    use super::*;

    #[test]
    fn every_icon_we_show_is_embedded() {
        for icon in [
            IconName::ArrowRight,
            IconName::Bot,
            IconName::ClockArrowLeft,
            IconName::Check,
            IconName::CircleX,
            IconName::Ellipsis,
            IconName::FileDown,
            IconName::FilePlus,
            IconName::FileText,
            IconName::Folder,
            IconName::FolderOpen,
            IconName::FolderPlus,
            IconName::GitBranch,
            IconName::Hammer,
            IconName::MessageSquareText,
            IconName::Moon,
            IconName::Plus,
            IconName::Star,
            IconName::Sun,
            IconName::TriangleAlert,
            IconName::Users,
            IconName::X,
        ] {
            let path = icon.path();
            assert!(matches!(AppAssets.load(&path), Ok(Some(_))), "{path}");
        }
    }
}
