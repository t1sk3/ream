//! What can be downloaded. The checksums are part of Rustex, so a changed file
//! on the server is refused. Linux builds are static where available, because
//! those run on every distribution.

use crate::Tool;

pub(crate) struct Download {
    pub tool: Tool,
    /// As in [`std::env::consts::OS`].
    pub os: &'static str,
    /// As in [`std::env::consts::ARCH`].
    pub arch: &'static str,
    pub url: &'static str,
    /// Bytes to download.
    pub size: u64,
    pub sha256: &'static str,
}

pub(crate) const DOWNLOADS: &[Download] = &[
    Download {
        tool: Tool::Tinymist,
        os: "macos",
        arch: "aarch64",
        url: "https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.14/tinymist-aarch64-apple-darwin.tar.gz",
        size: 30_843_356,
        sha256: "2fb28a4d3e31e0e5502cb9243561a94f594bfbd6a3caeed0ead71d2fbbc41669",
    },
    Download {
        tool: Tool::Tinymist,
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.14/tinymist-aarch64-pc-windows-msvc.zip",
        size: 28_756_778,
        sha256: "eea7e49a9f1fbfd2026b4da87a097e9d605afa49adf68b694553e15a92f87c41",
    },
    Download {
        tool: Tool::Tinymist,
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.14/tinymist-aarch64-unknown-linux-musl.tar.gz",
        size: 32_220_960,
        sha256: "4d0b806547def476391d5a67c0db7ffb52ed1e02e3078ff957981886f3f0e1d9",
    },
    Download {
        tool: Tool::Tinymist,
        os: "macos",
        arch: "x86_64",
        url: "https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.14/tinymist-x86_64-apple-darwin.tar.gz",
        size: 32_358_609,
        sha256: "d95aa2621b6b4f5493a22cbfa901a4d3cc1ca225d80e511fe263fa184f57e68d",
    },
    Download {
        tool: Tool::Tinymist,
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.14/tinymist-x86_64-pc-windows-msvc.zip",
        size: 30_080_018,
        sha256: "be57e4a5776ebebc231e9562f67454bf65f77633f5c29951e9c4dba9a83a99d1",
    },
    Download {
        tool: Tool::Tinymist,
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.14/tinymist-x86_64-unknown-linux-musl.tar.gz",
        size: 33_551_714,
        sha256: "425ec02e3371a0f5d8368fb27d50e7db17d0c7d7f5f9f98821cc55fd5440c4ea",
    },
    Download {
        tool: Tool::Texlab,
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/latex-lsp/texlab/releases/download/v5.26.0/texlab-aarch64-linux.tar.gz",
        size: 10_383_190,
        sha256: "a85cdfcd22454b8d8550f4b0f0620c45ab51760f302fac7a12bc18a890f70f8c",
    },
    Download {
        tool: Tool::Texlab,
        os: "macos",
        arch: "aarch64",
        url: "https://github.com/latex-lsp/texlab/releases/download/v5.26.0/texlab-aarch64-macos.tar.gz",
        size: 10_154_621,
        sha256: "af7972ffd230711ba04ada9b69cc32ce9111d9196ba69538062872faefdbee56",
    },
    Download {
        tool: Tool::Texlab,
        os: "windows",
        arch: "aarch64",
        url: "https://github.com/latex-lsp/texlab/releases/download/v5.26.0/texlab-aarch64-windows.zip",
        size: 9_853_223,
        sha256: "99b215e9a44169eb8d786c33484b963055e1c3dd40f68e14fcc47ae1c84e92c1",
    },
    Download {
        tool: Tool::Texlab,
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/latex-lsp/texlab/releases/download/v5.26.0/texlab-x86_64-alpine.tar.gz",
        size: 10_581_472,
        sha256: "66ed15ef745076a2d50594a13badbb9e8d54dd4eda2e2bbcf2bf9f8d97d27896",
    },
    Download {
        tool: Tool::Texlab,
        os: "macos",
        arch: "x86_64",
        url: "https://github.com/latex-lsp/texlab/releases/download/v5.26.0/texlab-x86_64-macos.tar.gz",
        size: 10_253_264,
        sha256: "6091611f756b28e1a57612b130c196df4b0bb6e22dde5cf5d890578513397daf",
    },
    Download {
        tool: Tool::Texlab,
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/latex-lsp/texlab/releases/download/v5.26.0/texlab-x86_64-windows.zip",
        size: 9_997_967,
        sha256: "cb028d44c3d2b85d36a2ed52d41a0ff43a341b1f04c500c56c4524c4eb72b316",
    },
    Download {
        tool: Tool::Tectonic,
        os: "macos",
        arch: "aarch64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-aarch64-apple-darwin.tar.gz",
        size: 21_704_674,
        sha256: "a3f1cac7c5678f01661a92212f58480ae3b0634115d880dbc59e2953ded45667",
    },
    Download {
        tool: Tool::Tectonic,
        os: "linux",
        arch: "aarch64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-aarch64-unknown-linux-musl.tar.gz",
        size: 9_926_834,
        sha256: "b10954a95404f3ab2328d2fa59a5ebab8e657f893fab096f98be8db7c0c979b8",
    },
    Download {
        tool: Tool::Tectonic,
        os: "macos",
        arch: "x86_64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-apple-darwin.tar.gz",
        size: 21_790_177,
        sha256: "7c90ef5b6ddb1eb1937e4337add5237b79338e4b9676459fa91187d24d6cdf80",
    },
    Download {
        tool: Tool::Tectonic,
        os: "windows",
        arch: "x86_64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-pc-windows-msvc.zip",
        size: 21_060_223,
        sha256: "f61ce51f0b0ade1015b7de7ef368541c5424e9756ecbd0d7af97d6d48030845f",
    },
    Download {
        tool: Tool::Tectonic,
        os: "linux",
        arch: "x86_64",
        url: "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz",
        size: 10_151_914,
        sha256: "8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7",
    },
];
