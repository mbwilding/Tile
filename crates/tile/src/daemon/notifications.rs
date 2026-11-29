//! Popups for Windows toast notifications, read with `UserNotificationListener`
//! (see [`tile_sys::notifications`]). `notifications.enabled` chooses when: left unset, only
//! while Tile hosts the shell, since that is when Explorer's own toasts don't show.

use tile_core::WindowId;
use tile_sys::notifications::{self, Access, Notification};

use super::Daemon;

impl Daemon {
    /// Whether notification popups should be running right now.
    fn notifications_wanted(&self) -> bool {
        self.loaded
            .config
            .notifications
            .enabled
            .unwrap_or_else(|| self.notify_host.is_some())
    }

    /// Applies the popup's current settings, and starts or stops the listener to match
    /// [`Self::notifications_wanted`]. Called after a config change and whenever shell hosting
    /// starts or stops, so this must stay cheap and quiet when there is nothing new to do.
    pub(super) fn update_notifications(&mut self) {
        let wanted = self.notifications_wanted();
        self.toast
            .set_settings(super::toast_settings(&self.loaded, wanted));
        if wanted {
            self.start_notifications();
        } else {
            self.notify_listener = None;
            self.notify_denied = false;
        }
    }

    /// Starts the listener if it isn't already running. Windows is only asked for permission
    /// once a run, and a refusal is only logged once, so this is safe to call on every retry.
    fn start_notifications(&mut self) {
        if self.notify_listener.is_some() {
            return;
        }
        match notifications::access_status() {
            Some(Access::Unspecified) => {
                if !self.notify_access_requested {
                    self.notify_access_requested = true;
                    // `request_access` blocks until the user answers a prompt, if Windows shows
                    // one, so it must not run on the daemon's own thread.
                    std::thread::spawn(|| {
                        notifications::request_access();
                    });
                }
                return;
            }
            Some(Access::Denied) | None => {
                self.warn_notifications_denied();
                return;
            }
            Some(Access::Allowed) => {}
        }
        let tx = self.notify_tx.clone();
        match notifications::Listener::spawn(move |notification| {
            let _ = tx.send(notification);
        }) {
            Some(listener) => {
                self.notify_listener = Some(listener);
                self.notify_denied = false;
                tracing::info!("notification popups started");
            }
            None => self.warn_notifications_denied(),
        }
    }

    fn warn_notifications_denied(&mut self) {
        if !self.notify_denied {
            self.notify_denied = true;
            tracing::warn!(
                "wanted notification popups, but Tile doesn't have permission to read \
                 notifications (check Settings, Notifications, for Tile)"
            );
        }
    }

    /// Shows `notification` as a popup on the focused monitor, or the first one if nothing is
    /// focused, unless `togglednd` has muted popups or `notifications.filter` mutes this app.
    pub(super) fn show_notification(&mut self, notification: Notification) {
        if self.dnd {
            return;
        }
        let outcome = self.loaded.notification_filters.resolve(&notification.app);
        if outcome.mute {
            return;
        }
        if let Some(area) = self.notification_area() {
            self.toast.show(notification, area, outcome.duration_ms);
        }
    }

    /// The work area popups show in: the focused monitor's, or the first one's.
    pub(super) fn notification_area(&self) -> Option<tile_core::Rect> {
        self.desktops
            .current_ref()
            .focused_monitor()
            .map(|m| m.work_area)
            .or_else(|| tile_platform::monitors().first().map(|m| m.work_area))
    }

    /// A popup was clicked: brings its app to the front, like clicking its taskbar button. A
    /// window of the app (switching workspace to it if need be) comes first, then starting it if
    /// Start lists it; otherwise the click only dismisses the popup, rather than Windows saying it
    /// can't find the app. This can only reach the app itself, not whatever the notification was
    /// about: see `tile_platform::toast`'s doc comment for why.
    pub(super) fn open_clicked_notification(&mut self, notification: Notification) {
        let Some(aumid) = notification.aumid else {
            return;
        };
        let program = tile_platform::app_program(&aumid);
        let by_id = |id: WindowId| {
            tile_sys::app_id::of_window(id.0).is_some_and(|a| a.eq_ignore_ascii_case(&aumid))
        };
        let by_program = |daemon: &Self, id: WindowId| {
            program.as_deref().is_some_and(|exe| {
                daemon
                    .windows
                    .info(id)
                    .is_some_and(|i| i.exe.eq_ignore_ascii_case(exe))
            })
        };
        let managed: Vec<WindowId> = self
            .desktops
            .managed()
            .into_iter()
            .filter(|id| self.desktops.is_current(*id))
            .collect();
        let window = managed
            .iter()
            .copied()
            .find(|id| by_id(*id))
            .or_else(|| managed.iter().copied().find(|id| by_program(self, *id)));
        if let Some(id) = window {
            self.focus_managed(id);
            return;
        }
        if tile_platform::focus_app_id(&aumid)
            || program.as_deref().is_some_and(tile_platform::focus_exe)
        {
            return;
        }
        if tile_platform::app_listed(&aumid) {
            crate::launch::start_app(&aumid, false);
        } else {
            tracing::debug!(
                "no window or Start entry for {} ({aumid}), so the click only dismissed it",
                notification.app
            );
        }
    }

    /// `togglednd`: mutes or unmutes popups, without touching Windows' own notification
    /// settings, so Focus Assist and Action Center behave exactly as the user set them.
    pub(super) fn toggle_dnd(&mut self) {
        self.dnd = !self.dnd;
        tracing::info!(
            "notification popups {}",
            if self.dnd { "muted" } else { "unmuted" }
        );
    }
}
