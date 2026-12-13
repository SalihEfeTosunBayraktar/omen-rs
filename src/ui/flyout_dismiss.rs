use std::time::{Duration, Instant};

// Açılır pencere odak kaybı ve tepsi tıklama sıçrama koruması / Flyout blur-hide & bounce guard
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FlyoutDismissGuard {
    opened_at: Option<Instant>,
    last_hidden_at: Option<Instant>,
    seen_focused: bool,
}

impl FlyoutDismissGuard {
    pub fn new() -> Self {
        Self::default()
    }

    // Pencere gösterildiğinde açılış zamanını damgalar ve odak bayrağını sıfırlar / Marks flyout shown
    pub fn on_shown(&mut self, now: Instant) {
        self.opened_at = Some(now);
        self.seen_focused = false;
    }

    // Pencere gizlendiğinde kapanış zamanını kaydederek tepsi sıçramasını izler / Marks flyout hidden
    pub fn on_hidden(&mut self, now: Instant) {
        self.last_hidden_at = Some(now);
        self.opened_at = None;
        self.seen_focused = false;
    }

    // Tepsi simgesi tıklaması odak kaybı gizlemesini tetiklediyse anlık yeniden açılmayı bastırır / Suppresses tray bounce
    pub fn should_suppress_tray_reopen(&self, now: Instant, debounce_ms: u64) -> bool {
        let Some(hidden_at) = self.last_hidden_at else {
            return false;
        };
        now.saturating_duration_since(hidden_at) < Duration::from_millis(debounce_ms)
    }

    // Odak kaybı veya hiç odaklanmama durumuna göre otomatik gizleme kararı verir / Decides blur auto-hide
    pub fn should_auto_hide(
        &mut self,
        focused: bool,
        now: Instant,
        grace_ms: u64,
        unfocused_timeout_ms: u64,
    ) -> bool {
        if focused {
            self.seen_focused = true;
            if self.opened_at.is_none() {
                self.opened_at = Some(now);
            }
            return false;
        }
        let Some(opened_at) = self.opened_at else {
            self.opened_at = Some(now);
            return false;
        };
        let elapsed = now.saturating_duration_since(opened_at);
        if self.seen_focused {
            elapsed >= Duration::from_millis(grace_ms)
        } else {
            elapsed >= Duration::from_millis(unfocused_timeout_ms)
        }
    }
}
