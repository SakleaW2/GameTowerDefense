use eframe::egui::{Pos2, Rect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    pub const UP: Self = Self::new(0.0, 1.0, 0.0);

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    #[inline]
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    #[inline]
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len > 1e-6 {
            self.scale(1.0 / len)
        } else {
            Self::UP
        }
    }
}

/// Column-major 4x4 matrix compatible with OpenGL (`transpose = false`).
#[derive(Debug, Clone, Copy)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Mat4 {
    pub fn mul(&self, rhs: &Self) -> Self {
        let mut out = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                out[col * 4 + row] = (0..4)
                    .map(|k| self.m[k * 4 + row] * rhs.m[col * 4 + k])
                    .sum();
            }
        }
        Self { m: out }
    }

    pub fn perspective_rh(fovy_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fovy_rad * 0.5).tan();
        let nf = 1.0 / (near - far);
        Self {
            m: [
                f / aspect.max(0.01), 0.0, 0.0, 0.0,
                0.0, f, 0.0, 0.0,
                0.0, 0.0, (far + near) * nf, -1.0,
                0.0, 0.0, (2.0 * far * near) * nf, 0.0,
            ],
        }
    }

    pub fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Self {
        let f = center.sub(eye).normalized();
        let s = f.cross(up).normalized();
        let u = s.cross(f);
        Self {
            m: [
                s.x, u.x, -f.x, 0.0,
                s.y, u.y, -f.y, 0.0,
                s.z, u.z, -f.z, 0.0,
                -s.dot(eye), -u.dot(eye), f.dot(eye), 1.0,
            ],
        }
    }

    pub fn mul_vec4(&self, x: f32, y: f32, z: f32, w: f32) -> [f32; 4] {
        [
            self.m[0] * x + self.m[4] * y + self.m[8] * z + self.m[12] * w,
            self.m[1] * x + self.m[5] * y + self.m[9] * z + self.m[13] * w,
            self.m[2] * x + self.m[6] * y + self.m[10] * z + self.m[14] * w,
            self.m[3] * x + self.m[7] * y + self.m[11] * z + self.m[15] * w,
        ]
    }

    pub fn inverse(&self) -> Option<Self> {
        let m = &self.m;
        let mut inv = [0.0f32; 16];

        inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15]
            + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
        inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15]
            - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
        inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15]
            + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
        inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14]
            - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];

        inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15]
            - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
        inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15]
            + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
        inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15]
            - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
        inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14]
            + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];

        inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15]
            + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
        inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15]
            - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
        inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15]
            + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
        inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14]
            - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];

        inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11]
            - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
        inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11]
            + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
        inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11]
            - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
        inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10]
            + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];

        let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
        if det.abs() < 1e-8 {
            return None;
        }
        let inv_det = 1.0 / det;
        for v in &mut inv {
            *v *= inv_det;
        }
        Some(Self { m: inv })
    }

    pub fn project_point(&self, p: Vec3, viewport: Rect) -> Option<Pos2> {
        let clip = self.mul_vec4(p.x, p.y, p.z, 1.0);
        if clip[3] <= 0.01 {
            return None;
        }
        let ndc_x = clip[0] / clip[3];
        let ndc_y = clip[1] / clip[3];
        let ndc_z = clip[2] / clip[3];
        if ndc_z < -1.1 || ndc_z > 1.1 {
            return None;
        }
        let sx = viewport.left() + (ndc_x * 0.5 + 0.5) * viewport.width();
        let sy = viewport.top() + (0.5 - ndc_y * 0.5) * viewport.height();
        Some(Pos2::new(sx, sy))
    }

    pub fn unproject_ground(&self, screen_pos: Pos2, viewport: Rect, ground_y: f32) -> Option<(f32, f32)> {
        let inv = self.inverse()?;
        let ndc_x = ((screen_pos.x - viewport.left()) / viewport.width().max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((screen_pos.y - viewport.top()) / viewport.height().max(1.0)) * 2.0;

        let n4 = inv.mul_vec4(ndc_x, ndc_y, -1.0, 1.0);
        let f4 = inv.mul_vec4(ndc_x, ndc_y, 1.0, 1.0);
        if n4[3].abs() < 1e-6 || f4[3].abs() < 1e-6 {
            return None;
        }
        let near = Vec3::new(n4[0] / n4[3], n4[1] / n4[3], n4[2] / n4[3]);
        let far = Vec3::new(f4[0] / f4[3], f4[1] / f4[3], f4[2] / f4[3]);
        let dir = far.sub(near);
        if dir.y.abs() < 1e-5 {
            return None;
        }
        let t = (ground_y - near.y) / dir.y;
        if t < 0.0 {
            return None;
        }
        let hit = near.add(dir.scale(t));
        Some((hit.x, hit.z))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Camera3D {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub is_tug: bool,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self::default_dual()
    }
}

impl Camera3D {
    pub fn default_dual() -> Self {
        Self {
            yaw: 0.12,
            pitch: 0.86,
            distance: 13.8,
            is_tug: false,
        }
    }

    pub fn default_tug() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.90,
            distance: 20.5,
            is_tug: true,
        }
    }

    pub fn reset(&mut self, is_tug: bool) {
        *self = if is_tug {
            Self::default_tug()
        } else {
            Self::default_dual()
        };
    }

    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        self.yaw -= delta_x * 0.008;
        self.pitch = (self.pitch + delta_y * 0.0065).clamp(0.42, 1.38);
    }

    pub fn zoom(&mut self, scroll_delta: f32) {
        let min_d = if self.is_tug { 11.0 } else { 7.5 };
        let max_d = if self.is_tug { 31.0 } else { 23.0 };
        self.distance = (self.distance - scroll_delta * 0.035).clamp(min_d, max_d);
    }

    pub fn target(&self) -> Vec3 {
        if self.is_tug {
            Vec3::new(9.0, 0.0, 5.0)
        } else {
            Vec3::new(5.0, 0.0, 5.0)
        }
    }

    pub fn eye(&self) -> Vec3 {
        let target = self.target();
        let cos_p = self.pitch.cos();
        let sin_p = self.pitch.sin();
        let (sin_y, cos_y) = self.yaw.sin_cos();
        Vec3::new(
            target.x + self.distance * cos_p * sin_y,
            target.y + self.distance * sin_p,
            target.z + self.distance * cos_p * cos_y,
        )
    }

    pub fn view_proj(&self, viewport: Rect) -> Mat4 {
        let aspect = (viewport.width() / viewport.height().max(1.0)).max(0.2);
        let proj = Mat4::perspective_rh(44.0_f32.to_radians(), aspect, 0.3, 120.0);
        let view = Mat4::look_at_rh(self.eye(), self.target(), Vec3::UP);
        proj.mul(&view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_camera_project_unproject_roundtrip() {
        let vp_rect = Rect::from_min_size(Pos2::new(400.0, 60.0), eframe::egui::Vec2::new(880.0, 620.0));
        let cam = Camera3D::default_dual();
        let vp = cam.view_proj(vp_rect);

        for (wx, wz) in [(5.0, 5.0), (1.5, 2.2), (8.4, 8.6), (0.5, 9.2)] {
            let screen = vp
                .project_point(Vec3::new(wx, 0.0, wz), vp_rect)
                .expect("point should project cleanly");
            let (ux, uz) = vp
                .unproject_ground(screen, vp_rect, 0.0)
                .expect("ray should intersect Y=0 plane");
            assert!(
                (ux - wx).abs() < 1e-3 && (uz - wz).abs() < 1e-3,
                "roundtrip mismatch: expected ({}, {}), got ({}, {})",
                wx,
                wz,
                ux,
                uz
            );
        }
    }
}
