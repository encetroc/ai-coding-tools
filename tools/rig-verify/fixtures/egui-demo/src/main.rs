use eframe::egui::{self, Color32, Key, Margin, RichText, Vec2};
use eframe::glow::HasContext;
use rig_bridge::core::RendererInfo;
use rig_bridge::desktop_egui::{EguiBridge, MutationRequest};
use serde_json::Value;
use std::env;

struct DemoApp {
    colour_mode: bool,
    clipped: bool,
    changed: bool,
    value: i64,
    step: String,
    pinned: bool,
    timeline: i64,
    moved: bool,
    covered: bool,
    increment_focused: bool,
    bridge: EguiBridge,
}

impl DemoApp {
    fn new(cc: &eframe::CreationContext<'_>, colour_mode: bool, clipped: bool) -> Self {
        let renderer = if let Some(gl) = &cc.gl {
            let name = unsafe { gl.get_parameter_string(eframe::glow::RENDERER) };
            let class = RendererInfo::classify_renderer(&name);
            RendererInfo::new(name, "opengl", class)
        } else {
            RendererInfo::new("unknown", "opengl", "unknown")
        };

        let (app_id, capabilities): (&str, &[&str]) = if colour_mode {
            ("devcheck.colour", &["get", "invoke"])
        } else {
            (
                "devcheck.counter",
                &["inspect", "get", "invoke", "set", "text", "select", "seek"],
            )
        };

        let bridge = EguiBridge::new(app_id, capabilities.iter().copied(), renderer);

        Self {
            colour_mode,
            clipped,
            changed: false,
            value: 0,
            step: "1".into(),
            pinned: false,
            timeline: 20,
            moved: false,
            covered: false,
            increment_focused: false,
            bridge,
        }
    }

    fn increment(&mut self) -> bool {
        if let Ok(s) = self.step.parse::<i64>() {
            if (1..=99).contains(&s) {
                self.value += s;
                return true;
            }
        }
        false
    }

    fn handle_mutation(&mut self, req: &MutationRequest) -> Result<Option<&'static str>, String> {
        if self.colour_mode {
            if req.op == "invoke" && req.id == "colour" {
                self.changed = true;
                return Ok(None);
            }
            return Err("unsupported operation".into());
        }

        match req.op.as_str() {
            "invoke" => match req.id.as_str() {
                "counter.increment" => {
                    if self.increment() {
                        return Ok(Some("counter.increment"));
                    }
                    Ok(None)
                }
                "counter.move" => {
                    self.moved = !self.moved;
                    Ok(None)
                }
                "counter.cover" => {
                    self.covered = true;
                    Ok(None)
                }
                _ => Err("unsupported".into()),
            },
            "set" | "text" => {
                if req.id != "counter.step" {
                    return Err("unsupported".into());
                }
                let s = match &req.value {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return Err("invalid value".into()),
                };
                let parsed: i64 = s.parse().map_err(|_| "invalid value".to_string())?;
                if !(1..=99).contains(&parsed) {
                    return Err("invalid value".into());
                }
                self.step = parsed.to_string();
                Ok(None)
            }
            "select" => {
                if req.id != "counter.pin" {
                    return Err("unsupported".into());
                }
                self.pinned = req
                    .value
                    .as_bool()
                    .ok_or_else(|| "invalid value".to_string())?;
                Ok(None)
            }
            "seek" => {
                if req.id != "counter.timeline" {
                    return Err("unsupported".into());
                }
                let n = req
                    .value
                    .as_i64()
                    .ok_or_else(|| "invalid value".to_string())?;
                if !(0..=100).contains(&n) {
                    return Err("invalid value".into());
                }
                self.timeline = n;
                Ok(None)
            }
            _ => Err("unsupported".into()),
        }
    }
}

impl eframe::App for DemoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.bridge.begin_frame(ctx);

        for pending in self.bridge.take_mutations() {
            match self.handle_mutation(pending.request()) {
                Ok(activated) => {
                    if let Some(id) = activated {
                        self.bridge.record_activation(id);
                    }
                    self.bridge.complete_mutation(pending, Ok(()));
                }
                Err(err) => self.bridge.complete_mutation(pending, Err(err)),
            }
        }

        if self.colour_mode {
            let bg = if self.changed {
                Color32::from_rgb(207, 67, 139) // #cf438b
            } else {
                Color32::from_rgb(53, 204, 114) // #35cc72
            };
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(bg))
                .show(ctx, |ui| {
                    let resp = ui.add_sized(
                        ui.available_size(),
                        egui::Button::new(
                            RichText::new("Change colour")
                                .color(Color32::BLACK)
                                .size(18.0),
                        )
                        .fill(bg),
                    );
                    if resp.clicked() {
                        self.changed = true;
                    }
                    self.bridge
                        .register_widget("colour", "button", "Change colour", &resp)
                        .actions(["invoke"])
                        .value(self.changed);
                });
            self.bridge.finish_frame(ctx);
            return;
        }

        // Handle Space / Return when Increment button is focused
        if self.increment_focused && !self.covered {
            let activate = ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
            if activate && self.increment() {
                self.bridge.record_activation("counter.increment");
            }
        }

        let margin = if self.moved {
            Margin {
                left: 48,
                right: 16,
                top: 64,
                bottom: 16,
            }
        } else {
            Margin::same(16)
        };

        self.bridge.register_window("counter", "Counter");

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0x18, 0x29, 0x36))
                    .inner_margin(margin),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                ui.label(RichText::new("COUNTER / SESSION").color(Color32::WHITE));

                let count_resp = ui.label(
                    RichText::new(self.value.to_string())
                        .color(Color32::WHITE)
                        .size(32.0)
                        .strong(),
                );
                self.bridge
                    .register_widget("counter.value", "label", "Count", &count_resp)
                    .parent("counter")
                    .value(self.value);

                let btn_label = if self.clipped { "Inc" } else { "Increment" };
                let btn_size = if self.clipped {
                    Vec2::new(40.0, 44.0)
                } else {
                    Vec2::new(220.0, 44.0)
                };
                let inc_resp = ui.add_sized(
                    btn_size,
                    egui::Button::new(
                        RichText::new(btn_label)
                            .color(Color32::from_rgb(0x10, 0x20, 0x28))
                            .strong(),
                    )
                    .fill(Color32::from_rgb(0x54, 0xe1, 0xb5)),
                );
                let mut activated = false;
                if inc_resp.clicked() && !self.covered {
                    activated = self.increment();
                    self.increment_focused = true;
                }
                self.bridge
                    .register_widget("counter.increment", "button", "Increment", &inc_resp)
                    .parent("counter")
                    .actions(["click", "invoke"])
                    .focused(self.increment_focused)
                    .occluded(self.covered)
                    .activate_if(activated);

                if self.covered {
                    let painter = ui.painter();
                    painter.rect_filled(inc_resp.rect, 4.0, Color32::from_rgb(0xff, 0xb7, 0x66));
                    painter.text(
                        inc_resp.rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Covered",
                        egui::FontId::proportional(14.0),
                        Color32::from_rgb(0x10, 0x20, 0x28),
                    );
                }

                ui.label(RichText::new("Step (1-99)").color(Color32::WHITE));
                let step_resp = ui.text_edit_singleline(&mut self.step);
                if step_resp.gained_focus() {
                    self.increment_focused = false;
                }
                self.bridge
                    .register_widget("counter.step", "textbox", "Step", &step_resp)
                    .parent("counter")
                    .actions(["set", "text"])
                    .value(self.step.clone())
                    .range(1, 99);

                let pin_resp = ui.checkbox(
                    &mut self.pinned,
                    RichText::new("Pinned").color(Color32::WHITE),
                );
                self.bridge
                    .register_widget("counter.pin", "checkbox", "Pinned", &pin_resp)
                    .parent("counter")
                    .actions(["select"])
                    .selected(self.pinned);

                let slider_resp = ui.add(egui::Slider::new(&mut self.timeline, 0..=100));
                self.bridge
                    .register_widget("counter.timeline", "slider", "Position", &slider_resp)
                    .parent("counter")
                    .actions(["seek"])
                    .value(self.timeline)
                    .range(0, 100);

                let move_resp = ui.button("Move");
                if move_resp.clicked() {
                    self.moved = !self.moved;
                }
                self.bridge
                    .register_widget("counter.move", "button", "Move", &move_resp)
                    .parent("counter")
                    .actions(["invoke"]);

                let cover_resp = ui.button("Cover");
                if cover_resp.clicked() {
                    self.covered = true;
                }
                self.bridge
                    .register_widget("counter.cover", "button", "Cover", &cover_resp)
                    .parent("counter")
                    .actions(["invoke"]);
            });

        self.bridge.finish_frame(ctx);
    }
}

fn main() -> eframe::Result<()> {
    for forbidden in ["DISPLAY", "NIRI_SOCKET", "WAYLAND_SOCKET"] {
        if env::var_os(forbidden).is_some() {
            panic!("unexpected inherited desktop route: {forbidden}");
        }
    }

    let args: Vec<String> = env::args().collect();
    let colour_mode = args.iter().any(|a| a == "--colour");
    let clipped = args.iter().any(|a| a == "--clipped");

    let (title, app_id, size) = if colour_mode {
        ("devcheck Wayland", "devcheck.colour", [360.0, 240.0])
    } else {
        ("Counter", "devcheck.counter", [420.0, 440.0])
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id(app_id)
            .with_decorations(false)
            .with_inner_size(size),
        ..Default::default()
    };

    eframe::run_native(
        title,
        options,
        Box::new(move |cc| Ok(Box::new(DemoApp::new(cc, colour_mode, clipped)))),
    )
}
