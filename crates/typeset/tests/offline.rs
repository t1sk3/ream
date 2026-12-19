//! Run twice with the same `XDG_CACHE_HOME` and `RUSTEX_TEST_LIST`, the second
//! time without a network and with `RUSTEX_TEST_OFFLINE` set:
//! `cargo test --test offline -- --ignored`, then the same in `unshare -rn`.

use std::{env, fs, path::PathBuf};

use rustex_typeset::{catalog::Catalog, typst::Compiler};

#[test]
#[ignore = "needs two runs"]
fn saved_packages_need_no_network() {
    let is_offline = env::var_os("RUSTEX_TEST_OFFLINE").is_some();
    let list = PathBuf::from(env::var_os("RUSTEX_TEST_LIST").unwrap());
    if is_offline {
        // As if it was saved long ago.
        let file = fs::File::options().write(true).open(&list).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
    }
    let catalog = Catalog::load(&list, None).unwrap();
    assert_eq!(catalog.problem.is_some(), is_offline);
    let found = catalog.search("oxifmt");
    assert_eq!(found[0].name, "oxifmt");
    assert_eq!(found[0].is_here(), is_offline);

    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = root.join("main.typ");
    let text = format!(
        "#import \"{}\": strfmt\n#strfmt(\"{{}}\", 1)",
        found[0].spec()
    );
    fs::write(&main, text).unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    assert!(output.pdf.is_some(), "{:?}", output.problems);
}
