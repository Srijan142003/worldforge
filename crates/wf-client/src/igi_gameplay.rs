#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponSlot {
    Knife,
    Pistol,
    Rifle,
    Binoculars,
    Medkit,
}

impl WeaponSlot {
    pub const ALL: [WeaponSlot; 5] = [
        WeaponSlot::Knife,
        WeaponSlot::Pistol,
        WeaponSlot::Rifle,
        WeaponSlot::Binoculars,
        WeaponSlot::Medkit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WeaponSlot::Knife => "[1] KNIFE",
            WeaponSlot::Pistol => "[2] 9MM SD",
            WeaponSlot::Rifle => "[3] M16/IGI",
            WeaponSlot::Binoculars => "[4] BINOC",
            WeaponSlot::Medkit => "[5] MEDKIT",
        }
    }

    pub fn max_mag(self) -> u16 {
        match self {
            WeaponSlot::Knife | WeaponSlot::Binoculars | WeaponSlot::Medkit => 0,
            WeaponSlot::Pistol => 15,
            WeaponSlot::Rifle => 30,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IgiInventory {
    pub active: WeaponSlot,
    pub rifle_mag: u16,
    pub rifle_reserve: u16,
    pub pistol_mag: u16,
    pub pistol_reserve: u16,
    pub medkits: u8,
    pub c4_charges: u8,
    pub objectives_done: u8,
    pub objectives_total: u8,
    pub recoil_px: f32,
    pub muzzle_frames: u8,
    pub zoomed: bool,
}

impl Default for IgiInventory {
    fn default() -> Self {
        Self {
            active: WeaponSlot::Rifle,
            rifle_mag: 30,
            rifle_reserve: 120,
            pistol_mag: 15,
            pistol_reserve: 60,
            medkits: 2,
            c4_charges: 2,
            objectives_done: 0,
            objectives_total: 3,
            recoil_px: 0.0,
            muzzle_frames: 0,
            zoomed: false,
        }
    }
}

impl IgiInventory {
    pub fn select_slot(&mut self, idx: usize) {
        if let Some(&slot) = WeaponSlot::ALL.get(idx) {
            self.active = slot;
            self.zoomed = matches!(slot, WeaponSlot::Binoculars);
        }
    }

    pub fn fire(&mut self) -> bool {
        match self.active {
            WeaponSlot::Knife => {
                self.recoil_px = 6.0;
                true
            }
            WeaponSlot::Pistol => {
                if self.pistol_mag == 0 {
                    return false;
                }
                self.pistol_mag -= 1;
                self.recoil_px = 8.0;
                self.muzzle_frames = 2;
                true
            }
            WeaponSlot::Rifle => {
                if self.rifle_mag == 0 {
                    return false;
                }
                self.rifle_mag -= 1;
                self.recoil_px = 11.0;
                self.muzzle_frames = 2;
                true
            }
            WeaponSlot::Binoculars => {
                self.zoomed = !self.zoomed;
                false
            }
            WeaponSlot::Medkit => {
                if self.medkits == 0 {
                    return false;
                }
                self.medkits -= 1;
                true
            }
        }
    }

    pub fn reload(&mut self) {
        match self.active {
            WeaponSlot::Rifle => {
                let need = WeaponSlot::Rifle.max_mag().saturating_sub(self.rifle_mag);
                let take = need.min(self.rifle_reserve);
                self.rifle_mag += take;
                self.rifle_reserve -= take;
            }
            WeaponSlot::Pistol => {
                let need = WeaponSlot::Pistol.max_mag().saturating_sub(self.pistol_mag);
                let take = need.min(self.pistol_reserve);
                self.pistol_mag += take;
                self.pistol_reserve -= take;
            }
            _ => {}
        }
    }

    pub fn tick_fx(&mut self) {
        self.recoil_px = (self.recoil_px * 0.72).max(0.0);
        self.muzzle_frames = self.muzzle_frames.saturating_sub(1);
    }

    pub fn ammo_readout(&self) -> String {
        match self.active {
            WeaponSlot::Knife => "MELEE READY".to_string(),
            WeaponSlot::Binoculars => {
                if self.zoomed {
                    "ZOOM 4X".to_string()
                } else {
                    "OPTICS READY".to_string()
                }
            }
            WeaponSlot::Medkit => format!("MEDKITS: {} | C4: {}", self.medkits, self.c4_charges),
            WeaponSlot::Pistol => format!("{}/{}", self.pistol_mag, self.pistol_reserve),
            WeaponSlot::Rifle => format!("{}/{}", self.rifle_mag, self.rifle_reserve),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StairRun {
    pub start: [i32; 3],
    pub step_dir: [i32; 2],
    pub steps: i32,
    pub material: u8,
}

pub fn igi_sector_stair_runs(mid_x: i32, z0: i32, z1: i32, mid_z: i32) -> Vec<StairRun> {
    vec![
        // HQ front exterior assault stairs
        StairRun {
            start: [mid_x - 1, 1, (z1 - 9).max(z0 + 4)],
            step_dir: [0, 1],
            steps: 4,
            material: 2,
        },
        // South gatehouse tower access stairs
        StairRun {
            start: [mid_x + 4, 1, z0 + 1],
            step_dir: [0, 1],
            steps: 3,
            material: 3,
        },
        // North ridge / fuel depot approach stairs
        StairRun {
            start: [mid_x, 1, (mid_z + 10).min(z1 - 1)],
            step_dir: [0, 1],
            steps: 4,
            material: 4,
        },
    ]
}
