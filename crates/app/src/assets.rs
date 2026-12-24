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
        ArrowLeftRight,
        BetweenHorizontalStart,
        BetweenVerticalStart,
        Bold,
        BringToFront,
        Circle,
        CircleQuestionMark,
        ClockArrowLeft,
        Close,
        Copy,
        Crop,
        DecimalsArrowRight,
        Diamond,
        Equal,
        Eraser,
        File,
        FileDown,
        FilePlus,
        FileSpreadsheet,
        FileUp,
        FolderPlus,
        GitBranch,
        Grid3x3,
        Hammer,
        Heading,
        ImagePlus,
        ListOrdered,
        MessageSquareText,
        Minus,
        MoveRight,
        MoveUpRight,
        Redo2,
        Rows3,
        Scan,
        SendToBack,
        SlidersHorizontal,
        Spline,
        SquareFunction,
        SquarePlus,
        TableCellsMerge,
        TableCellsSplit,
        TextAlignCenter,
        TextAlignEnd,
        TextAlignStart,
        Trash,
        Triangle,
        Type,
        Undo2,
        Unlink,
        Users,
        WandSparkles,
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
            IconName::ArrowLeftRight,
            IconName::ArrowRight,
            IconName::BetweenHorizontalStart,
            IconName::BetweenVerticalStart,
            IconName::Bold,
            IconName::Bot,
            IconName::BringToFront,
            IconName::Circle,
            IconName::CircleQuestionMark,
            IconName::Diamond,
            IconName::Triangle,
            IconName::Check,
            IconName::CircleX,
            IconName::ClockArrowLeft,
            IconName::Close,
            IconName::Copy,
            IconName::Crop,
            IconName::ImagePlus,
            IconName::MoveUpRight,
            IconName::Type,
            IconName::DecimalsArrowRight,
            IconName::Ellipsis,
            IconName::Equal,
            IconName::Eraser,
            IconName::File,
            IconName::FileDown,
            IconName::FilePlus,
            IconName::FileSpreadsheet,
            IconName::FileText,
            IconName::FileUp,
            IconName::Folder,
            IconName::FolderOpen,
            IconName::FolderPlus,
            IconName::GitBranch,
            IconName::Grid3x3,
            IconName::Hammer,
            IconName::Heading,
            IconName::ListOrdered,
            IconName::SquareTerminal,
            IconName::MessageSquareText,
            IconName::Minus,
            IconName::Moon,
            IconName::MoveRight,
            IconName::Plus,
            IconName::Redo2,
            IconName::Rows3,
            IconName::Scan,
            IconName::SendToBack,
            IconName::SlidersHorizontal,
            IconName::Spline,
            IconName::SquareFunction,
            IconName::SquarePlus,
            IconName::Star,
            IconName::Sun,
            IconName::TableCellsMerge,
            IconName::TableCellsSplit,
            IconName::TextAlignCenter,
            IconName::TextAlignEnd,
            IconName::TextAlignStart,
            IconName::Trash,
            IconName::TriangleAlert,
            IconName::Undo2,
            IconName::Unlink,
            IconName::Users,
            IconName::WandSparkles,
            IconName::X,
        ] {
            let path = icon.path();
            assert!(matches!(AppAssets.load(&path), Ok(Some(_))), "{path}");
        }
    }
}
