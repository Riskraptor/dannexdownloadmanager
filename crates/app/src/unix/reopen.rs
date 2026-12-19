//! macOS: DDM opened again while it runs (a click on its icon in the Dock): its main window comes
//! back, closed or minimized.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use objc2::rc::Retained;
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObject,
    NSString,
};

/// The Apple event's class and code (`kCoreEventClass`, `kAEReopenApplication`).
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");

struct Ivars {
    tx: Sender<mdm_ipc::Incoming>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and Reopen doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DDMReopen"]
    #[ivars = Ivars]
    struct Reopen;

    impl Reopen {
        /// AppKit installs its own handlers as the app starts; this is its moment for an app's
        /// (installed earlier, AppKit's would take their place). AppKit's own brings back a
        /// minimized window, not one that was closed.
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _note: &NSNotification) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            // SAFETY: the selector is this class's, taking (event, reply) as the manager calls
            // it; the handler lives as long as DDM (`on_reopen`). The codes are the 32-bit ones
            // of an AEEventClass and an AEEventID.
            unsafe {
                let _: () = msg_send![&*manager, setEventHandler: self,
                    andSelector: sel!(reopen:withReplyEvent:),
                    forEventClass: CORE_EVENT_CLASS, andEventID: REOPEN];
            }
        }

        /// As a second start: the window comes back in front.
        #[unsafe(method(reopen:withReplyEvent:))]
        fn reopen(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            tracing::info!("opened again from the Dock: the window comes back");
            let again = mdm_ipc::Incoming::new(mdm_ipc::Command::default());
            let _ = self.ivars().tx.send(again);
            (self.ivars().wake)();
        }
    }
);

/// Bring the main window back from now on when DDM is opened again (called on the main thread,
/// before the window's event loop starts).
pub fn on_reopen(tx: Sender<mdm_ipc::Incoming>, wake: Arc<dyn Fn() + Send + Sync>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let this = Reopen::alloc(mtm).set_ivars(Ivars { tx, wake });
    // SAFETY: NSObject's init, on the object just allocated with its ivars set.
    let this: Retained<Reopen> = unsafe { msg_send![super(this), init] };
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
    // Neither the notification centre nor the event manager keeps its observer or handler.
    std::mem::forget(this);
}
