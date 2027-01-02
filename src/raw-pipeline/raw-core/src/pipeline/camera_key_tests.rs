use super::*;
use crate::types::{
    adjustment::{BlackWhiteMode, ToneCurveMode, WbMethod, WbScaleVersion, WbSource},
    local_adjustment::{LocalAdjustment, MaskRaster},
    Crop, ToneCurve,
};
use std::sync::Arc;

pub(in crate::pipeline::sensor_share) trait Edited {
    fn edited(&self) -> Self;
}

impl Edited for f32 {
    fn edited(&self) -> Self {
        self + 7.0
    }
}

impl Edited for bool {
    fn edited(&self) -> Self {
        !self
    }
}

impl Edited for String {
    fn edited(&self) -> Self {
        format!("{self}edited")
    }
}

impl Edited for ToneCurve {
    fn edited(&self) -> Self {
        Self {
            points: vec![(0.0, 0.2), (1.0, 0.7)],
        }
    }
}

impl Edited for Crop {
    fn edited(&self) -> Self {
        Self {
            right: 0.5,
            ..*self
        }
    }
}

impl Edited for Vec<LocalAdjustment> {
    fn edited(&self) -> Self {
        vec![LocalAdjustment::brush(Default::default())]
    }
}

impl Edited for Vec<Arc<MaskRaster>> {
    fn edited(&self) -> Self {
        vec![Arc::new(MaskRaster::from_u8(1, "", 1, 1, &[255]))]
    }
}

macro_rules! edited_enum {
    ($($name:ident: $a:ident <-> $b:ident),* $(,)?) => {$(
        impl Edited for $name {
            fn edited(&self) -> Self {
                if *self == Self::$a { Self::$b } else { Self::$a }
            }
        }
    )*};
}

edited_enum!(
    BlackWhiteMode: Off <-> On,
    ToneCurveMode: PerChannel <-> RatioPreserving,
    WbMethod: Cat16 <-> DiagonalRec2020,
    WbScaleVersion: V1 <-> V2,
    WbSource: AsShot <-> Auto,
);

fn key(model: &AdjustmentModel, edge: u32) -> CameraKey {
    CameraKey::new(model, RenderQuality::Preview, edge)
}

#[test]
fn only_a_camera_input_changes_the_key() {
    let opened = AdjustmentModel::default();
    let edited = with_every_late_edit(opened.clone());
    assert!(edited != opened);
    assert!(key(&edited, 40) == key(&opened, 40));
    assert!(key(&opened, 24) != key(&opened, 40));
    let lens = AdjustmentModel {
        lens_correction_ca: 0.0,
        ..opened.clone()
    };
    assert!(key(&lens, 40) != key(&opened, 40));
}
