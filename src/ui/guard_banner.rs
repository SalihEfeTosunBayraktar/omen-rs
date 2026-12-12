use egui::{Label, RichText, Ui};

use crate::model::watchdog::{ThermalGuardReason, ThermalGuardStatus};
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::UiState;
use crate::ui::theme_bridge::ThemeBridge;

// Acil termal koruma devreye girdiğinde yüksek görünürlüklü kırmızı uyarı şeridi çizer / Emergency banner
pub fn render_thermal_guard_banner(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    status: &ThermalGuardStatus,
) {
    let ThermalGuardStatus::Triggered { reason, temp_c } = status else {
        return;
    };
    let p = &theme.palette;
    let reason_text = state.text(reason_key(*reason));
    let headline = format!("{} — {reason_text} ({temp_c:.0}°C)", state.text("guard.banner_title"));
    theme.banner_frame(p.danger).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Alert, theme.config.layout.icon_md, p.danger));
            ui.vertical(|ui| {
                ui.add(Label::new(RichText::new(headline).color(p.danger).strong()).wrap());
                ui.add(
                    Label::new(
                        RichText::new(state.text("guard.banner_desc"))
                            .size(theme.config.typography.caption)
                            .color(p.text_primary),
                    )
                    .wrap(),
                );
            });
        });
    });
    ui.add_space(theme.config.spacing.sm);
}

fn reason_key(reason: ThermalGuardReason) -> &'static str {
    match reason {
        ThermalGuardReason::CpuOvertemp => "guard.reason_cpu",
        ThermalGuardReason::GpuOvertemp => "guard.reason_gpu",
        ThermalGuardReason::FanStall => "guard.reason_stall",
    }
}
