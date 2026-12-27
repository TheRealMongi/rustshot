//! Small error window shown when capture or a child stage fails.
//! Also hosts the cancellable wait shown while a screenshot is in progress.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Align2, Color32, CornerRadius, Key, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::theme;
use crate::theme::*;
use crate::widgets::*;

pub struct MessageApp {
    message: String,
    hint: String,
    result: Arc<Mutex<i32>>,
}

impl MessageApp {
    fn draw_ui(&mut self, ui: &mut Ui) -> Option<i32> {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect().expand(2.0);
        let p = ui.painter_at(rect);

        vertical_gradient(
            &p,
            rect,
            Color32::from_rgb(13, 19, 27),
            Color32::from_rgb(8, 12, 17),
        );
        radial_glow(
            &p,
            Pos2::new(rect.max.x - 30.0, rect.min.y + 10.0),
            300.0,
            DANGER,
            10,
        );
        radial_glow(
            &p,
            Pos2::new(rect.min.x + 40.0, rect.max.y - 10.0),
            260.0,
            ACCENT,
            8,
        );

        let left = rect.min.x + 28.0;
        let right = rect.max.x - 28.0;
        let top = rect.min.y + 24.0;

        // Brand
        brand_mark(
            &p,
            Rect::from_min_size(Pos2::new(left, top), Vec2::splat(30.0)),
            true,
        );
        p.text(
            Pos2::new(left + 40.0, top + 15.0),
            Align2::LEFT_CENTER,
            "RustShot",
            font_bold(17.0),
            TEXT,
        );

        // Main card
        let card_rect = Rect::from_min_max(
            Pos2::new(left, top + 50.0),
            Pos2::new(right, rect.max.y - 24.0),
        );
        card(&p, card_rect, 16, CARD, BORDER_SOFT);

        let ix = card_rect.min.x + 24.0;
        let iy = card_rect.min.y + 22.0;

        // Icon tile
        let tile = Rect::from_min_size(Pos2::new(ix, iy), Vec2::splat(46.0));
        p.rect_filled(tile, CornerRadius::same(13), alpha(DANGER, 28));
        p.rect_stroke(
            tile,
            CornerRadius::same(13),
            Stroke::new(1.0, alpha(DANGER, 90)),
            StrokeKind::Inside,
        );
        icon(&p, Icon::Alert, tile.shrink(11.0), DANGER, 2.0);

        p.text(
            Pos2::new(ix + 60.0, iy + 4.0),
            Align2::LEFT_TOP,
            "Capture didn't work",
            font_bold(20.0),
            TEXT,
        );
        p.text(
            Pos2::new(ix + 60.0, iy + 30.0),
            Align2::LEFT_TOP,
            "Nothing was saved.",
            font_regular(12.5),
            MUTED,
        );

        // Message
        let wrap_w = card_rect.width() - 48.0;
        let galley = p.layout(self.message.clone(), font_regular(14.0), TEXT_SOFT, wrap_w);
        p.galley(Pos2::new(ix, iy + 72.0), galley, TEXT_SOFT);

        // Hint
        let hint_y = card_rect.max.y - 78.0;
        let lock_rect = Rect::from_center_size(Pos2::new(ix + 7.0, hint_y), Vec2::splat(14.0));
        icon(&p, Icon::Info, lock_rect, CYAN, 1.5);
        p.text(
            Pos2::new(ix + 20.0, hint_y),
            Align2::LEFT_CENTER,
            &self.hint,
            font_regular(12.0),
            MUTED,
        );

        // Buttons
        let btn_y = card_rect.max.y - 52.0;
        let btn_h = 38.0;
        let close_rect = Rect::from_min_size(
            Pos2::new(card_rect.max.x - 24.0 - 108.0, btn_y),
            Vec2::new(108.0, btn_h),
        );
        let retry_rect = Rect::from_min_size(
            Pos2::new(close_rect.min.x - 10.0 - 150.0, btn_y),
            Vec2::new(150.0, btn_h),
        );

        let mut out = None;
        if button(
            ui,
            close_rect,
            "msg_close",
            ButtonSpec::secondary("Close", None).centered(),
        )
        .clicked()
        {
            out = Some(0);
        }
        if button(
            ui,
            retry_rect,
            "msg_retry",
            ButtonSpec::primary("Try again", Some(Icon::Refresh)).centered(),
        )
        .clicked()
        {
            out = Some(20);
        }

        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if esc {
            out = Some(0);
        } else if enter {
            out = Some(20);
        }
        out
    }
}

impl eframe::App for MessageApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let mut code = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG0))
            .show(ui, |ui| {
                code = self.draw_ui(ui);
            });
        if let Some(c) = code {
            if let Ok(mut r) = self.result.lock() {
                *r = c;
            }
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Outcome of the capture wait window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturingOutcome {
    Waiting,
    Finished,
    Cancelled,
    WindowFailed,
}

struct CapturingApp {
    finished: Arc<AtomicBool>,
    outcome: Arc<Mutex<CapturingOutcome>>,
}

impl CapturingApp {
    fn finish(&self, outcome: CapturingOutcome, ctx: &egui::Context) {
        if let Ok(mut slot) = self.outcome.lock() {
            *slot = capturing_outcome_after(*slot, outcome);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn poll_wait(&mut self, ctx: &egui::Context) -> bool {
        if self.finished.load(Ordering::SeqCst) {
            self.finish(CapturingOutcome::Finished, ctx);
            return true;
        }
        let cancelled = self
            .outcome
            .lock()
            .map(|slot| *slot == CapturingOutcome::Cancelled)
            .unwrap_or(false);
        if cancelled || ctx.input(|i| i.viewport().close_requested()) {
            self.finish(CapturingOutcome::Cancelled, ctx);
            return true;
        }
        false
    }

    fn draw_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.poll_wait(&ctx) {
            return;
        }

        let rect = ui.max_rect().expand(2.0);
        let p = ui.painter_at(rect);
        vertical_gradient(
            &p,
            rect,
            Color32::from_rgb(13, 19, 27),
            Color32::from_rgb(8, 12, 17),
        );
        radial_glow(
            &p,
            Pos2::new(rect.max.x - 24.0, rect.min.y + 8.0),
            220.0,
            ACCENT,
            8,
        );

        let left = rect.min.x + 24.0;
        let top = rect.min.y + 20.0;
        brand_mark(
            &p,
            Rect::from_min_size(Pos2::new(left, top), Vec2::splat(28.0)),
            true,
        );
        p.text(
            Pos2::new(left + 38.0, top + 14.0),
            Align2::LEFT_CENTER,
            "RustShot",
            font_bold(16.0),
            TEXT,
        );

        p.text(
            Pos2::new(left, top + 58.0),
            Align2::LEFT_TOP,
            "Capturing…",
            font_bold(22.0),
            TEXT,
        );
        p.text(
            Pos2::new(left, top + 90.0),
            Align2::LEFT_TOP,
            "The screenshot is being taken. Esc cancels.",
            font_regular(13.0),
            MUTED,
        );

        let btn = Rect::from_min_size(
            Pos2::new(rect.max.x - 24.0 - 108.0, rect.max.y - 24.0 - 38.0),
            Vec2::new(108.0, 38.0),
        );
        if button(
            ui,
            btn,
            "capturing_cancel",
            ButtonSpec::secondary("Cancel", None).centered(),
        )
        .clicked()
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.finish(CapturingOutcome::Cancelled, &ctx);
            return;
        }

        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

impl eframe::App for CapturingApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _ = self.poll_wait(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG0))
            .show(ui, |ui| {
                self.draw_ui(ui);
            });
    }
}

fn capturing_outcome_after(current: CapturingOutcome, next: CapturingOutcome) -> CapturingOutcome {
    match current {
        CapturingOutcome::Waiting => next,
        CapturingOutcome::Finished
        | CapturingOutcome::Cancelled
        | CapturingOutcome::WindowFailed => current,
    }
}

/// Show a cancellable “Capturing…” window until `finished` is set.
pub fn run_capturing(finished: Arc<AtomicBool>) -> CapturingOutcome {
    if finished.load(Ordering::SeqCst) {
        return CapturingOutcome::Finished;
    }
    let outcome = Arc::new(Mutex::new(CapturingOutcome::Waiting));
    let app_finished = finished.clone();
    let app_outcome = outcome.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustShot — Capturing")
            .with_app_id("rustshot-capturing")
            .with_inner_size([420.0, 220.0])
            .with_min_inner_size([420.0, 220.0])
            .with_max_inner_size([420.0, 220.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(theme::app_icon()),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(CapturingApp {
                finished: app_finished,
                outcome: app_outcome,
            }))
        }),
    ) {
        eprintln!("rustshot: Could not open the capturing window: {e}");
        return CapturingOutcome::WindowFailed;
    }
    let reported = outcome
        .lock()
        .map(|slot| *slot)
        .unwrap_or(CapturingOutcome::Waiting);
    match reported {
        CapturingOutcome::Cancelled => CapturingOutcome::Cancelled,
        CapturingOutcome::Finished => CapturingOutcome::Finished,
        CapturingOutcome::Waiting | CapturingOutcome::WindowFailed => {
            if finished.load(Ordering::SeqCst) {
                CapturingOutcome::Finished
            } else {
                CapturingOutcome::Cancelled
            }
        }
    }
}

/// Show the error window. Returns 20 for "Try again", 0 for close.
pub fn run(message: String, hint: String) -> i32 {
    let result: Arc<Mutex<i32>> = Arc::new(Mutex::new(0));
    let app_result = result.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustShot — Error")
            .with_app_id("rustshot-error")
            .with_inner_size([580.0, 340.0])
            .with_min_inner_size([580.0, 340.0])
            .with_max_inner_size([580.0, 340.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(theme::app_icon()),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(MessageApp {
                message,
                hint,
                result: app_result,
            }))
        }),
    ) {
        eprintln!("rustshot: Could not open the error window: {e}");
        return 1;
    }
    result.lock().map(|r| *r).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capturing_cancel_wins_over_a_late_finish() {
        assert_eq!(
            capturing_outcome_after(CapturingOutcome::Cancelled, CapturingOutcome::Finished),
            CapturingOutcome::Cancelled
        );
        assert_eq!(
            capturing_outcome_after(CapturingOutcome::Finished, CapturingOutcome::Cancelled),
            CapturingOutcome::Finished
        );
        assert_eq!(
            capturing_outcome_after(CapturingOutcome::Waiting, CapturingOutcome::Cancelled),
            CapturingOutcome::Cancelled
        );
    }
}
