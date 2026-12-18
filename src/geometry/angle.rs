#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Angle {
    radians: f32,
}

impl Angle {
    pub fn radians(radians: f32) -> Angle {
        Angle { radians }
    }

    pub fn degrees(degrees: f32) -> Angle {
        Angle {
            radians: degrees.to_radians(),
        }
    }

    pub(crate) fn in_radians(self) -> f32 {
        self.radians
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_turn_in_degrees_equals_pi_radians() {
        assert_eq!(Angle::degrees(180.0), Angle::radians(std::f32::consts::PI));
    }
}
