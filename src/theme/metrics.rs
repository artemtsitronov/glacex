#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub control_height_sm: f32,
    pub control_height_md: f32,
    pub control_height_lg: f32,

    pub control_pad_x: f32,
    pub control_pad_y: f32,

    pub radius_xs: f32,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub radius_full: f32,

    pub space_1: f32,
    pub space_2: f32,
    pub space_3: f32,
    pub space_4: f32,
    pub space_6: f32,
    pub space_8: f32,

    pub border_width: f32,
    pub focus_ring_width: f32,
    pub focus_ring_offset: f32,

    pub control_min_width: f32,
    pub field_pad_x: f32,
    pub icon_size: f32,
    pub icon_stroke: f32,
    pub icon_gap: f32,

    pub checkbox_size: f32,
    pub radio_size: f32,
    pub radio_dot: f32,

    pub switch_width: f32,
    pub switch_height: f32,
    pub switch_thumb_inset: f32,

    pub slider_track: f32,
    pub slider_thumb: f32,
    pub progress_height: f32,

    pub badge_height: f32,
    pub badge_pad_x: f32,

    pub tab_height: f32,
    pub tab_underline: f32,

    pub accordion_row_height: f32,
    pub accordion_pad_x: f32,

    pub card_pad: f32,

    pub scrollbar_thumb: f32,
    pub scrollbar_inset: f32,

    pub textarea_min_height: f32,
    pub textarea_line_height: f32,

    pub select_option_height: f32,
}

impl Metrics {
    // sharp and dense: 32px controls, 4px corners, 2px for small parts
    // (checkbox, badge, scrollbar thumb), 1px borders, 1px focus ring
    pub const DEFAULT: Metrics = Metrics {
        control_height_sm: 24.0,
        control_height_md: 32.0,
        control_height_lg: 40.0,
        control_pad_x: 14.0,
        control_pad_y: 6.0,
        radius_xs: 2.0,
        radius_sm: 4.0,
        radius_md: 6.0,
        radius_lg: 8.0,
        radius_full: 9999.0,
        space_1: 4.0,
        space_2: 8.0,
        space_3: 12.0,
        space_4: 16.0,
        space_6: 24.0,
        space_8: 32.0,

        border_width: 1.0,
        focus_ring_width: 1.0,
        focus_ring_offset: 2.0,

        control_min_width: 80.0,
        field_pad_x: 10.0,
        icon_size: 14.0,
        icon_stroke: 1.5,
        icon_gap: 8.0,

        checkbox_size: 16.0,
        radio_size: 16.0,
        radio_dot: 6.0,

        switch_width: 36.0,
        switch_height: 20.0,
        switch_thumb_inset: 3.0,

        slider_track: 4.0,
        slider_thumb: 14.0,
        progress_height: 4.0,

        badge_height: 20.0,
        badge_pad_x: 6.0,

        tab_height: 32.0,
        tab_underline: 2.0,

        accordion_row_height: 40.0,
        accordion_pad_x: 12.0,

        card_pad: 16.0,

        scrollbar_thumb: 6.0,
        scrollbar_inset: 3.0,

        textarea_min_height: 80.0,
        textarea_line_height: 20.0,

        select_option_height: 28.0,
    };
}

impl Default for Metrics {
    #[inline]
    fn default() -> Self {
        Self::DEFAULT
    }
}
