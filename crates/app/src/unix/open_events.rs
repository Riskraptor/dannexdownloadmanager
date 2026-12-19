//! What macOS hands DDM to open: a .torrent double-clicked in Finder or dropped on DDM's icon in
//! the Dock, a magnet or eD2k link clicked in a browser. They come as Apple events, never on the
//! command line, also to a DDM already running; each goes down the command channel as the same
//! thing on Windows' or Linux's command line does (`mdm_ipc::parse_args`). The app's Info.plist
//! (tools/installer/build-macos.sh) tells macOS that DDM opens them; being the one that does by
//! default is the person's ask (Torrent settings, Options → eD2k), made here through Launch
//! Services.

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObject,
    NSString,
};

use crate::assoc::{Holder, Offered};

/// Apple event codes (four characters): open documents, get URL, and an event's direct object
/// (the files, the link).
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const INTERNET_EVENT_CLASS: u32 = u32::from_be_bytes(*b"GURL");
const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

/// The app's identifier and the .torrent type, as Info.plist names them.
const BUNDLE_ID: &str = "io.github.riskraptor.dannexdownloadmanager";
const TORRENT_TYPE: &str = "org.bittorrent.torrent";
const MAGNET: &str = "magnet";
const ED2K: &str = "ed2k";

struct Ivars {
    sink: mdm_ipc::Sink,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and OpenEvents doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DDMOpenEvents"]
    #[ivars = Ivars]
    struct OpenEvents;

    impl OpenEvents {
        /// AppKit installs its own handlers as the app starts, and dispatches the events that
        /// launched it after this notification: Apple's moment for an app's own handlers
        /// (installed earlier, AppKit's would replace them).
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _note: &NSNotification) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            // SAFETY: both selectors are this class's, taking (event, reply) as the manager
            // calls them; the handler lives as long as DDM (`start`). The event codes are
            // AEEventClass and AEEventID, 32-bit codes.
            unsafe {
                let _: () = msg_send![&*manager, setEventHandler: self,
                    andSelector: sel!(openDocuments:withReplyEvent:),
                    forEventClass: CORE_EVENT_CLASS, andEventID: OPEN_DOCUMENTS];
                let _: () = msg_send![&*manager, setEventHandler: self,
                    andSelector: sel!(getURL:withReplyEvent:),
                    forEventClass: INTERNET_EVENT_CLASS, andEventID: GET_URL];
            }
        }

        #[unsafe(method(openDocuments:withReplyEvent:))]
        fn open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            for path in direct_object(event).map(|l| file_paths(&l)).unwrap_or_default() {
                self.hand(path);
            }
        }

        #[unsafe(method(getURL:withReplyEvent:))]
        fn get_url(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            if let Some(link) = direct_object(event).and_then(|d| link(&d)) {
                self.hand(link);
            }
        }
    }
);

impl OpenEvents {
    /// A file's path or a link to the app, as its command line would.
    fn hand(&self, item: String) {
        match mdm_ipc::parse_args(std::slice::from_ref(&item)) {
            Some(cmd) => {
                tracing::info!("opened from the system: one item");
                self.ivars().sink.send(cmd);
            }
            None => tracing::info!("opened from the system, not a kind DDM opens"),
        }
    }
}

/// Receive these events from now on (`main` calls it on the main thread, before the window's
/// event loop starts).
pub fn receive_opened(sink: mdm_ipc::Sink) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let this = OpenEvents::alloc(mtm).set_ivars(Ivars { sink });
    // SAFETY: NSObject's init, on the object just allocated with its ivars set.
    let this: Retained<OpenEvents> = unsafe { msg_send![super(this), init] };
    let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
    // SAFETY: the selector is this class's and takes the notification.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
            &this,
            sel!(willFinishLaunching:),
            Some(&*name),
            None,
        );
    }
    // Neither the notification centre nor the event manager keeps its observer or handler: this
    // one lives as long as DDM.
    std::mem::forget(this);
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn LSSetDefaultHandlerForURLScheme(scheme: *const c_void, bundle_id: *const c_void) -> i32;
    fn LSCopyDefaultHandlerForURLScheme(scheme: *const c_void) -> *mut c_void;
    fn LSSetDefaultRoleHandlerForContentType(
        content_type: *const c_void,
        role: u32,
        bundle_id: *const c_void,
    ) -> i32;
    fn LSCopyDefaultRoleHandlerForContentType(
        content_type: *const c_void,
        role: u32,
    ) -> *mut c_void;
}

/// kLSRolesAll: viewer, editor, shell.
const ALL_ROLES: u32 = 0xFFFF_FFFF;

fn cf(s: &NSString) -> *const c_void {
    (s as *const NSString).cast()
}

/// The app Launch Services names by `id`, for people.
fn holder_of(id: Option<Retained<NSString>>) -> Holder {
    let Some(id) = id else {
        return Holder::default();
    };
    if id.to_string().eq_ignore_ascii_case(BUNDLE_ID) {
        return Holder {
            ours: true,
            name: Some("Dannex Download Manager".to_owned()),
        };
    }
    // The app's own name: its bundle's, else its identifier.
    let name = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&id)
        .and_then(|u| u.path())
        .and_then(|p| {
            std::path::Path::new(&p.to_string())
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| id.to_string());
    Holder {
        ours: false,
        name: Some(name),
    }
}

fn scheme_holder(scheme: &str) -> Holder {
    let scheme = NSString::from_str(scheme);
    // SAFETY: NSString is toll-free bridged to CFString. A Copy function's result is ours to
    // release, which Retained does; null (nothing opens it) is None.
    holder_of(unsafe {
        Retained::from_raw(LSCopyDefaultHandlerForURLScheme(cf(&scheme)).cast::<NSString>())
    })
}

/// Who opens .torrent files and magnet links now.
pub(super) fn mac_torrent_holders() -> crate::assoc::Holders {
    let torrent = NSString::from_str(TORRENT_TYPE);
    // SAFETY: as `scheme_holder`.
    let torrent = holder_of(unsafe {
        Retained::from_raw(
            LSCopyDefaultRoleHandlerForContentType(cf(&torrent), ALL_ROLES).cast::<NSString>(),
        )
    });
    crate::assoc::Holders {
        torrent,
        magnet: scheme_holder(MAGNET),
    }
}

/// Who opens eD2k links now.
pub(super) fn mac_ed2k_holder() -> Holder {
    scheme_holder(ED2K)
}

/// Make DDM what opens links of `scheme`. A copy started outside its app has nothing to
/// register, and Launch Services says so.
fn take_scheme(scheme: &str) -> bool {
    let (scheme, id) = (NSString::from_str(scheme), NSString::from_str(BUNDLE_ID));
    // SAFETY: NSString is toll-free bridged to CFString; the strings outlive the call.
    unsafe { LSSetDefaultHandlerForURLScheme(cf(&scheme), cf(&id)) == 0 }
}

fn offered(done: bool) -> Offered {
    if done {
        Offered::Done
    } else {
        Offered::NotWritten
    }
}

/// Make DDM what opens .torrent files and magnet links, as the person asked.
pub(super) fn mac_offer_torrents() -> Offered {
    let (torrent, id) = (
        NSString::from_str(TORRENT_TYPE),
        NSString::from_str(BUNDLE_ID),
    );
    // SAFETY: as `take_scheme`.
    let files =
        unsafe { LSSetDefaultRoleHandlerForContentType(cf(&torrent), ALL_ROLES, cf(&id)) == 0 };
    offered(take_scheme(MAGNET) && files)
}

/// Make DDM what opens eD2k links, as the person asked.
pub(super) fn mac_offer_ed2k() -> Offered {
    offered(take_scheme(ED2K))
}

fn direct_object(event: &NSAppleEventDescriptor) -> Option<Retained<NSAppleEventDescriptor>> {
    // SAFETY: paramDescriptorForKeyword: takes an AEKeyword (a 32-bit code).
    unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] }
}

/// The paths of an open-documents event's files (a list, numbered from 1, of file URLs or
/// aliases).
fn file_paths(list: &NSAppleEventDescriptor) -> Vec<String> {
    (1..=list.numberOfItems())
        .filter_map(|i| list.descriptorAtIndex(i))
        .filter_map(|d| d.fileURLValue())
        .filter_map(|u| u.path())
        .map(|p| p.to_string())
        .collect()
}

/// A get-URL event's link.
fn link(d: &NSAppleEventDescriptor) -> Option<String> {
    d.stringValue()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSURL;

    /// The files of an open-documents event, as Finder sends them, and a magnet link's get-URL
    /// event become what DDM's command line takes.
    #[test]
    fn finder_events_become_commands() {
        let list = NSAppleEventDescriptor::listDescriptor();
        let files = ["/Users/me/Downloads/film.torrent", "/tmp/a b/two.torrent"];
        for (i, p) in files.iter().enumerate() {
            let url = NSURL::fileURLWithPath(&NSString::from_str(p));
            list.insertDescriptor_atIndex(
                &NSAppleEventDescriptor::descriptorWithFileURL(&url),
                i as isize + 1,
            );
        }
        assert_eq!(file_paths(&list), files);
        let cmd = mdm_ipc::parse_args(&file_paths(&list)[..1]).unwrap();
        assert_eq!(cmd.url.as_deref(), Some(files[0]));
        let magnet = "magnet:?xt=urn:btih:7acf8fb590b2060dd9c3146ef770169d593433b0&dn=x";
        let d = NSAppleEventDescriptor::descriptorWithString(&NSString::from_str(magnet));
        let cmd = mdm_ipc::parse_args(&[link(&d).unwrap()]).unwrap();
        assert_eq!(cmd.url.as_deref(), Some(magnet));
        assert!(file_paths(&NSAppleEventDescriptor::listDescriptor()).is_empty());
    }

    /// The app's Info.plist names the identifier and the types used here.
    #[test]
    fn the_info_plist_names_them() {
        let script = include_str!("../../../../tools/installer/build-macos.sh");
        for name in [
            BUNDLE_ID,
            TORRENT_TYPE,
            "<string>magnet</string>",
            "<string>ed2k</string>",
        ] {
            assert!(script.contains(name), "{name}");
        }
    }
}
