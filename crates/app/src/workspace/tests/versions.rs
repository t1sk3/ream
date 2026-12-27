//! What people see when two versions of Ream cannot share.

use ream_collab::vault::{FolderStore, Invitation, Store as _, mailbox_in};

use super::*;

#[gpui_kit::test]
fn a_shared_folder_says_which_version_it_needs(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new(&[("main.typ", "= One\n")], cx);
    let shared = tempfile::tempdir().unwrap();
    fixture.update(cx, |this, _, cx| {
        this.share_through(shared.path(), cx).unwrap()
    });
    cx.run_until_parked();
    let invite = fixture.update(cx, |this, _, _| {
        this.sharing.sealed.as_ref().unwrap().invite.clone()
    });
    let invitation = Invitation::parse(&invite.unwrap()).unwrap();

    // A change that a newer Ream wrote in its own way.
    let mut change = vec![0xff; 40];
    change.extend(b"99.1.2\x06\x01written by ream");
    let store = FolderStore::new(&mailbox_in(shared.path(), invitation.project));
    let sealed = invitation.key.seal(&change).unwrap();
    store
        .add_change("00000000000000aa-00000001", &sealed)
        .unwrap();
    let sync = |cx: &mut TestAppContext| {
        fixture.update(cx, |this, _, cx| this.sync_sealed(cx));
        cx.run_until_parked();
    };
    sync(cx);
    fixture.update(cx, |this, _, _| {
        let status = this.status.to_string();
        assert!(status.contains("Install Ream 99.1.2"), "{status}");
        assert!(!this.sharing.sealed.as_ref().unwrap().is_idle());
        this.status = "Something else".into();
    });
    // The status bar says it once; the button goes on saying it.
    sync(cx);
    fixture.update(cx, |this, _, _| assert_eq!(this.status, "Something else"));
}
