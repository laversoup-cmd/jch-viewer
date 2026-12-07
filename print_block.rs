    /// 彩稿打印取景框（图像像素）。
    fn print_box_region(&self) -> Option<(u32, u32, u32, u32)> {
        let doc = self.doc.as_ref()?;
        let (sw, sh) = (doc.header.width, doc.header.height);
        let r = self.print_box.and_then(|r| r.clipped(sw, sh))?;
        Some((r.x as u32, r.y as u32, r.w as u32, r.h as u32))
    }

    /// 进入取景模式：画布上出现一个固定尺寸的框，拖着选要打印的花型。
    fn start_pick_print(&mut self) {
        let Some(d) = self.doc.as_ref() else {
            return;
        };
        let dpi = if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 };
        let (sw, sh) = (d.header.width, d.header.height);
        let side = (PRINT_BOX_MM / 25.4 * dpi).round() as i32;
        let w = side.min(sw as i32).max(8) as u32;
        let h = side.min(sh as i32).max(8) as u32;
        // 以当前视图中心为框心；缩放过就落在看的位置上
        let cx = self.center.x.round() as i32;
        let cy = self.center.y.round() as i32;
        let x = (cx - w as i32 / 2).clamp(0, (sw as i32 - w as i32).max(0));
        let y = (cy - h as i32 / 2).clamp(0, (sh as i32 - h as i32).max(0));
        self.print_box = Some(Rect::new(x, y, w, h));
        self.picking_print = true;
        self.picking_tile = false;
        self.print_open = false;
        self.rect_anchor = None;
        self.rect_preview = None;
        self.status = format!(
            "拖动橙色框选择要打印的花型（{:.0}×{:.0} mm，Enter 确认，Esc 取消）",
            w as f32 / dpi * 25.4,
            h as f32 / dpi * 25.4
        );
        self.dirty = true;
    }

    /// 纸张（毫米）。打印单必须竖放：表头和填写区都在花型下面。
    fn sheet_paper_mm(&self) -> (f32, f32) {
        match self.print_paper {
            0 => (148.0, 210.0),
            1 => (210.0, 297.0),
            2 => (297.0, 420.0),
            3 => (420.0, 594.0),
            _ => (self.print_pw_mm.max(20.0), self.print_ph_mm.max(20.0)),
        }
    }

    /// 按当前设置算「花型在纸上多大」，返回 (缩放, 宽mm, 高mm, 是否放不下)。
    fn sheet_layout(&self) -> Option<(f32, f32, f32, bool)> {
        let d = self.doc.as_ref()?;
        let dpi = if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 };
        let (rx, ry, rw, rh) = self.print_box_region()?;
        let _ = (rx, ry);
        let mm_w = rw as f32 / dpi * 25.4;
        let mm_h = rh as f32 / dpi * 25.4;
        let (pw, ph) = self.sheet_paper_mm();
        let m = self.print_margin_mm;
        let avail_w = (pw - 2.0 * m).max(5.0);
        let reserved = 16.0 + (self.pm_color_rows as f32 * 7.0).max(60.0);
        let avail_h = (ph - 2.0 * m - reserved).max(20.0);
        let fit = (avail_w / mm_w).min(avail_h / mm_h);
        let scale = if self.print_fit { fit.min(1.0) } else { 1.0 };
        let over = mm_w * scale > avail_w + 0.01 || mm_h * scale > avail_h + 0.01;
        Some((scale, mm_w * scale, mm_h * scale, over))
    }

    /// 合成打印单里的花型位图（备料 300 dpi）。
    fn sheet_bitmap(&self) -> Option<(u32, u32, Vec<u8>, f32, f32)> {
        let dpi = match self.doc.as_ref() {
            Some(d) => {
                if d.header.dpi > 1.0 {
                    d.header.dpi
                } else {
                    360.0
                }
            }
            None => return None,
        };
        let (rx, ry, rw, rh) = self.print_box_region()?;
        let (scale, mm_w, mm_h, _) = self.sheet_layout()?;
        let _ = scale;
        let out_w = ((mm_w / 25.4 * 300.0).round() as u32).clamp(1, rw.max(1));
        let out_h = ((mm_h / 25.4 * 300.0).round() as u32).clamp(1, rh.max(1));
        let _ = dpi;
        let (w, h, dib) = self.compose_dib_scaled(rx, ry, rw, rh, out_w, out_h)?;
        Some((w, h, dib, mm_w, mm_h))
    }

    /// 色块（按第 1..N 套顺序）。
    fn sheet_chips(&self) -> Vec<(u8, u8, u8)> {
        let nch = self.doc.as_ref().map(|d| d.planes.len()).unwrap_or(0);
        (1..=nch)
            .map(|p| {
                let c = self.pal.color(jch::channel_of(p, nch));
                (c[0], c[1], c[2])
            })
            .collect()
    }

    fn sheet_rows(&self) -> Vec<(String, String)> {
        vec![
            ("布种".to_owned(), self.pm_breed.clone()),
            ("光源".to_owned(), self.pm_light.clone()),
            ("印花工艺".to_owned(), self.pm_craft.clone()),
            ("抬头".to_owned(), self.pm_head.clone()),
        ]
    }

    /// 彩稿打印：花型 1:1 + 表头 + 填写栏，走系统打印对话框。
    fn print_sheet_now(&mut self) {
        if self.print_box_region().is_none() {
            self.print_msg = "还没选打印区：先点「在画布上选打印区」".to_owned();
            return;
        }
        let t0 = std::time::Instant::now();
        let Some((w, h, dib, mm_w, mm_h)) = self.sheet_bitmap() else {
            self.print_msg = "彩色合成失败".to_owned();
            return;
        };
        let t_compose = t0.elapsed().as_secs_f64();
        let (pw, ph) = self.sheet_paper_mm();
        let chips = self.sheet_chips();
        let rows = self.sheet_rows();
        let fname = self.pm_filename.clone();
        let sheet = print_win::Sheet {
            img_w: w,
            img_h: h,
            dib: &dib,
            img_mm_w: mm_w,
            img_mm_h: mm_h,
            page_mm_w: pw,
            page_mm_h: ph,
            margin_mm: self.print_margin_mm,
            filename: &fname,
            chips: &chips,
            rows: &rows,
            color_rows: self.pm_color_rows,
        };
        match print_win::print_sheet(&sheet) {
            Ok(m) => {
                self.print_msg = format!("{m}（合成 {t_compose:.2}s）");
                self.status = self.print_msg.clone();
            }
            Err(e) => {
                self.print_msg = format!("打印：{e}");
                self.status = self.print_msg.clone();
            }
        }
    }

    /// 打印单缩略预览（改了纸张/边距/信息就重画）。
    fn sheet_preview(&mut self, ctx: &egui::Context) -> Option<(u32, u32)> {
        let (scale, mm_w, mm_h, over) = self.sheet_layout()?;
        let (pw, ph) = self.sheet_paper_mm();
        let (rx, ry, rw, rh) = self.print_box_region()?;
        let sig = format!(
            "{}|{}|{}|{}|{}|{:.2}|{:.1}|{:.1}|{}|{}|{}|{}|{}|{}|{}|{:.2}",
            rx,
            ry,
            rw,
            rh,
            self.print_paper,
            pw,
            ph,
            self.print_margin_mm,
            self.pm_color_rows,
            self.pm_filename,
            self.pm_breed,
            self.pm_light,
            self.pm_craft,
            self.pm_head,
            self.print_fit,
            scale
        );
        if let Some((s, tex)) = &self.print_prev {
            if *s == sig {
                return Some((tex.size()[0] as u32, tex.size()[1] as u32));
            }
        }
        let (w, h, dib, mm_w2, mm_h2) = self.sheet_bitmap()?;
        let _ = (mm_w, mm_h);
        let chips = self.sheet_chips();
        let rows = self.sheet_rows();
        let fname = self.pm_filename.clone();
        let sheet = print_win::Sheet {
            img_w: w,
            img_h: h,
            dib: &dib,
            img_mm_w: mm_w2,
            img_mm_h: mm_h2,
            page_mm_w: pw,
            page_mm_h: ph,
            margin_mm: self.print_margin_mm,
            filename: &fname,
            chips: &chips,
            rows: &rows,
            color_rows: self.pm_color_rows,
        };
        let px_w = 640u32;
        let (pw2, ph2, px) = print_win::render_sheet_preview(&sheet, px_w)?;
        // DIB 是 BGR、自底向上 → egui 要 RGBA、自上而下
        let mut img = egui::ColorImage::new([pw2 as usize, ph2 as usize], egui::Color32::WHITE);
        let stride = ((pw2 as usize * 3) + 3) / 4 * 4;
        for y in 0..ph2 as usize {
            let src_row = (ph2 as usize - 1 - y) * stride;
            for x in 0..pw2 as usize {
                let o = src_row + x * 3;
                img.pixels[y * pw2 as usize + x] = egui::Color32::from_rgb(px[o + 2], px[o + 1], px[o]);
            }
        }
        let tex = ctx.load_texture("print_sheet_prev", img, egui::TextureOptions::LINEAR);
        self.print_prev = Some((sig, tex));
        let _ = over;
        Some((pw2, ph2))
    }

    fn print_window(&mut self, ctx: &egui::Context) {
        if !self.print_open {
            return;
        }
        let mut open_flag = true;
        let mut go = false;
        let mut repick = false;
        egui::Window::new("彩稿打印")
            .collapsible(false)
            .resizable(false)
            .default_width(660.0)
            .open(&mut open_flag)
            .show(ctx, |ui| {
                if self.doc.is_none() {
                    ui.label("没有打开的文件");
                    return;
                }
                // 打印区
                if let Some((rx, ry, rw, rh)) = self.print_box_region() {
                    let dpi = self
                        .doc
                        .as_ref()
                        .map(|d| if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 })
                        .unwrap_or(360.0);
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "打印区 {}×{} px（{:.1}×{:.1} mm） 于 ({},{})",
                            rw,
                            rh,
                            rw as f32 / dpi * 25.4,
                            rh as f32 / dpi * 25.4,
                            rx,
                            ry
                        ));
                        if ui.button("重新选…").clicked() {
                            repick = true;
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label("还没有选打印区");
                        if ui.button("在画布上选…").clicked() {
                            repick = true;
                        }
                    });
                }
                ui.separator();

                // 纸张 / 边距 / 缩放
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
                    "放不下时自动缩小（关 = 严格 1:1，超出部分打不出来）",
                );

                ui.separator();
                ui.label("打印单信息（留空就只印标签，手写填）");
                egui::Grid::new("pm")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("文件名");
                        ui.text_edit_singleline(&mut self.pm_filename);
                        ui.end_row();
                        ui.label("布种");
                        ui.text_edit_singleline(&mut self.pm_breed);
                        ui.end_row();
                        ui.label("光源");
                        ui.text_edit_singleline(&mut self.pm_light);
                        ui.end_row();
                        ui.label("印花工艺");
                        ui.text_edit_singleline(&mut self.pm_craft);
                        ui.end_row();
                        ui.label("抬头");
                        ui.text_edit_singleline(&mut self.pm_head);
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
                            "纸面放不下（花型 + 表头 + 填写区），换大纸或勾上自动缩小",
                        );
                    }
                }

                // 缩略预览
                if let Some((w, h)) = self.sheet_preview(ctx) {
                    let max_w = 620.0f32;
                    let sc = (max_w / w as f32).min(1.0);
                    if let Some((_, tex)) = &self.print_prev {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(w as f32 * sc, h as f32 * sc)),
                        );
                    }
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("打印…").clicked() {
                        go = true;
                    }
                    if ui.button("关闭").clicked() {
                        self.print_open = false;
                    }
                });
                ui.label("纸张最终以打印对话框里选的为准；两边不一致会缩放或裁切。");
                if !self.print_msg.is_empty() {
                    ui.separator();
                    ui.label(&self.print_msg);
                }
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

