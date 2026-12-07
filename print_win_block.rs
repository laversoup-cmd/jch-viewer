    fn print_window(&mut self, ctx: &egui::Context) {
        if !self.print_open {
            return;
        }
        let mut open_flag = true;
        let mut go = false;
        let mut repick = false;
        // 窗口高度压在屏幕内，保证底部的「打印…」永远点得到
        let max_h = (ctx.screen_rect().height() - 80.0).max(420.0);
        egui::Window::new("彩稿打印")
            .collapsible(false)
            .resizable(false)
            .default_width(700.0)
            .max_height(max_h)
            .open(&mut open_flag)
            .show(ctx, |ui| {
                if self.doc.is_none() {
                    ui.label("没有打开的文件");
                    return;
                }
                // 左：设置项　右：打印单预览
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(370.0, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            if let Some((rx, ry, rw, rh)) = self.print_box_region() {
                                let dpi = self
                                    .doc
                                    .as_ref()
                                    .map(|d| if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 })
                                    .unwrap_or(360.0);
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "打印区 {:.1}×{:.1} mm（{}×{} px）",
                                        rw as f32 / dpi * 25.4,
                                        rh as f32 / dpi * 25.4,
                                        rw,
                                        rh
                                    ));
                                    if ui.button("重新选…").clicked() {
                                        repick = true;
                                    }
                                });
                                ui.weak(format!("取景起点 ({rx},{ry})"));
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label("还没有选打印区");
                                    if ui.button("在画布上选…").clicked() {
                                        repick = true;
                                    }
                                });
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("纸张");
                                egui::ComboBox::from_id_salt("paper")
                                    .selected_text(match self.print_paper {
                                        0 => "A5 148×210",
                                        1 => "A4 210×297",
                                        2 => "A3 297×420",
                                        3 => "A2 420×594",
                                        _ => "自定义",
                                    })
                                    .show_ui(ui, |ui| {
                                        let names = [
                                            "A5 148×210",
                                            "A4 210×297",
                                            "A3 297×420",
                                            "A2 420×594",
                                            "自定义",
                                        ];
                                        for (i, t) in names.iter().enumerate() {
                                            ui.selectable_value(&mut self.print_paper, i, *t);
                                        }
                                    });
                                ui.label("边距");
                                ui.add(
                                    egui::DragValue::new(&mut self.print_margin_mm)
                                        .speed(0.5)
                                        .range(0.0..=40.0)
                                        .suffix(" mm"),
                                );
                            });
                            if self.print_paper == 4 {
                                ui.horizontal(|ui| {
                                    ui.label("自定义 宽");
                                    ui.add(
                                        egui::DragValue::new(&mut self.print_pw_mm)
                                            .speed(1.0)
                                            .range(20.0..=2000.0),
                                    );
                                    ui.label("高");
                                    ui.add(
                                        egui::DragValue::new(&mut self.print_ph_mm)
                                            .speed(1.0)
                                            .range(20.0..=2000.0),
                                    );
                                    ui.label("mm");
                                });
                            }
                            ui.checkbox(
                                &mut self.print_fit,
                                "放不下时自动缩小（关 = 严格 1:1）",
                            );
                            ui.separator();
                            ui.weak("打印单信息（留空就只印标签，手写填）");
                            egui::Grid::new("pm")
                                .num_columns(2)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("文件名");
                                    ui.add_sized(
                                        [230.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_filename),
                                    );
                                    ui.end_row();
                                    ui.label("布种");
                                    ui.add_sized(
                                        [230.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_breed),
                                    );
                                    ui.end_row();
                                    ui.label("光源");
                                    ui.add_sized(
                                        [230.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_light),
                                    );
                                    ui.end_row();
                                    ui.label("印花工艺");
                                    ui.add_sized(
                                        [230.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_craft),
                                    );
                                    ui.end_row();
                                    ui.label("抬头");
                                    ui.add_sized(
                                        [230.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_head),
                                    );
                                    ui.end_row();
                                    ui.label("配色行数");
                                    ui.add(
                                        egui::DragValue::new(&mut self.pm_color_rows)
                                            .speed(1)
                                            .range(1..=20),
                                    );
                                    ui.end_row();
                                });
                            ui.separator();
                            if let Some((_sc, w, h, over)) = self.sheet_layout() {
                                let (pw, ph) = self.sheet_paper_mm();
                                ui.label(format!(
                                    "花型 {:.1}×{:.1} mm 于 {:.0}×{:.0} mm 纸",
                                    w, h, pw, ph
                                ));
                                if over {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(200, 60, 60),
                                        "纸面放不下（花型+表头+填写区）",
                                    );
                                }
                            }
                        },
                    );
                    ui.separator();
                    // 右：整张单子的缩略预览
                    ui.vertical(|ui| {
                        ui.weak("预览");
                        if let Some((w, h)) = self.sheet_preview(ctx) {
                            let rest = (max_h - 140.0).max(160.0);
                            let sc = (270.0 / w as f32).min(rest / h as f32).min(1.0);
                            if let Some((_, tex)) = &self.print_prev {
                                ui.add(
                                    egui::Image::new(tex).fit_to_exact_size(egui::vec2(
                                        w as f32 * sc,
                                        h as f32 * sc,
                                    )),
                                );
                            }
                        }
                    });
                });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [120.0, 32.0],
                            egui::Button::new(egui::RichText::new("打印…").size(16.0).strong()),
                        )
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("关闭").clicked() {
                        self.print_open = false;
                    }
                    if !self.print_msg.is_empty() {
                        ui.label(&self.print_msg);
                    }
                });
                ui.label("纸张最终以打印对话框里选的为准；两边不一致会缩放或裁切。");
            });
        if repick {
            self.start_pick_print();
            return;
        }
        if go {
            self.print_sheet_now();
        }
        if !open_flag {
            self.print_open = false;
        }
    }

