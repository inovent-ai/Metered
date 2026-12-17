use crate::models::HealthStatus;
use tauri::image::Image;

pub const TRAY_ICON_SIZE: u32 = 44;

fn status_dot_rgb(status: HealthStatus) -> [u8; 3] {
    match status {
        HealthStatus::Normal | HealthStatus::Unknown => [34, 197, 94], // #22C55E Green
        HealthStatus::Warning | HealthStatus::Error => [245, 158, 11], // #F59E0B Amber/Yellow
        HealthStatus::Critical => [239, 68, 68],                      // #EF4444 Red
    }
}

fn blend_px(rgba: &mut [u8], size: usize, x: usize, y: usize, color: [u8; 3], alpha: f32) {
    if alpha <= 0.0 || x >= size || y >= size {
        return;
    }
    let idx = (y * size + x) * 4;
    let src_a = alpha.clamp(0.0, 1.0);
    let dst_a = rgba[idx + 3] as f32 / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let src_c = color[c] as f32;
        let dst_c = rgba[idx + c] as f32;
        rgba[idx + c] = ((src_c * src_a + dst_c * dst_a * (1.0 - src_a)) / out_a).round() as u8;
    }
    rgba[idx + 3] = (out_a * 255.0).round() as u8;
}

fn dist_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return (px - x1).hypot(py - y1);
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0);
    (px - (x1 + t * dx)).hypot(py - (y1 + t * dy))
}

pub fn render_tray_rgba(status: HealthStatus) -> Vec<u8> {
    let size = TRAY_ICON_SIZE as usize;
    let mut rgba = vec![0u8; size * size * 4];
    let s = size as f32;

    let gx = s * 0.46;
    let gy = s * 0.52;
    let arc_r = s * 0.30;

    let dot_cx = s * 0.78;
    let dot_cy = s * 0.78;
    let dot_r = s * 0.175;
    let dot_rgb = status_dot_rgb(status);

    let nx1 = gx;
    let ny1 = gy;
    let nx2 = gx + s * 0.18;
    let ny2 = gy - s * 0.19;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            let dx = px - gx;
            let dy = py - gy;
            let dist = dx.hypot(dy);
            let angle = dy.atan2(dx);
            let in_arc = angle <= 0.42 || angle >= std::f32::consts::PI - 0.42;

            // Subtle dark halo behind gauge arc & needle for universal light/dark menu-bar contrast
            if in_arc {
                let halo_d = (dist - arc_r).abs() - 3.6;
                if halo_d < 1.0 {
                    let a = (0.5 - halo_d).clamp(0.0, 1.0) * 0.55;
                    blend_px(&mut rgba, size, x, y, [15, 23, 42], a);
                }
            }
            let needle_halo = dist_to_segment(px, py, nx1, ny1, nx2, ny2) - 3.0;
            if needle_halo < 1.0 {
                let a = (0.5 - needle_halo).clamp(0.0, 1.0) * 0.55;
                blend_px(&mut rgba, size, x, y, [15, 23, 42], a);
            }

            // Crisp bright gauge arc
            if in_arc {
                let arc_d = (dist - arc_r).abs() - 2.1;
                if arc_d < 1.0 {
                    let a = (0.5 - arc_d).clamp(0.0, 1.0);
                    blend_px(&mut rgba, size, x, y, [244, 247, 252], a);
                }
            }

            // Crisp needle
            let needle_d = dist_to_segment(px, py, nx1, ny1, nx2, ny2) - 1.7;
            if needle_d < 1.0 {
                let a = (0.5 - needle_d).clamp(0.0, 1.0);
                blend_px(&mut rgba, size, x, y, [244, 247, 252], a);
            }

            // Pivot dot
            let pivot_d = dist - 2.6;
            if pivot_d < 1.0 {
                let a = (0.5 - pivot_d).clamp(0.0, 1.0);
                blend_px(&mut rgba, size, x, y, [244, 247, 252], a);
            }

            // Bottom-right status badge ring + vivid fill
            let d_dot = (px - dot_cx).hypot(py - dot_cy);
            let ring_d = d_dot - (dot_r + 1.8);
            if ring_d < 1.0 {
                let a = (0.5 - ring_d).clamp(0.0, 1.0) * 0.92;
                blend_px(&mut rgba, size, x, y, [15, 23, 42], a);
            }
            let fill_d = d_dot - dot_r;
            if fill_d < 1.0 {
                let a = (0.5 - fill_d).clamp(0.0, 1.0);
                blend_px(&mut rgba, size, x, y, dot_rgb, a);
            }
        }
    }

    rgba
}

pub fn render_tray_icon(status: HealthStatus) -> Image<'static> {
    let rgba = render_tray_rgba(status);
    Image::new_owned(rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dot_pixel(rgba: &[u8]) -> [u8; 4] {
        let cx = (TRAY_ICON_SIZE as f32 * 0.78) as usize;
        let cy = (TRAY_ICON_SIZE as f32 * 0.78) as usize;
        let idx = (cy * TRAY_ICON_SIZE as usize + cx) * 4;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    }

    #[test]
    fn renders_44x44_rgba_with_distinct_status_colors() {
        let normal = render_tray_rgba(HealthStatus::Normal);
        let warning = render_tray_rgba(HealthStatus::Warning);
        let critical = render_tray_rgba(HealthStatus::Critical);

        let expected_len = (TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4) as usize;
        assert_eq!(normal.len(), expected_len);
        assert_eq!(warning.len(), expected_len);
        assert_eq!(critical.len(), expected_len);

        let p_norm = sample_dot_pixel(&normal);
        let p_warn = sample_dot_pixel(&warning);
        let p_crit = sample_dot_pixel(&critical);

        assert!(p_norm[1] > p_norm[0] && p_norm[3] > 240); // Green dominant
        assert!(p_warn[0] > 200 && p_warn[1] > 120 && p_warn[3] > 240); // Amber/yellow
        assert!(p_crit[0] > p_crit[1] && p_crit[0] > 200 && p_crit[3] > 240); // Red dominant
    }
}
