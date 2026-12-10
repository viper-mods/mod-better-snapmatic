//! Clean frame: turns off depth of field and/or the vignette with a timecycle modifier, and puts
//! it back every few seconds so cutscenes and interiors don't reset it.

use viper::{DataFile, DataFileKind, Flow, Game, Result, TaskId};

use crate::settings::FrameMode;

/// The three timecycle modifiers (loaded into the game as a data file).
const TIMECYCLE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<timecycle_modifier_data version="1.000000">
  <modifier name="viper_ndv_no_vignette" description="" groupApplyTag="final" localApplyIndex="0" userFlags="0">
    <postfx_vignette_intensity>0.000000 0.000000</postfx_vignette_intensity>
  </modifier>
  <modifier name="viper_ndv_no_dof" description="" groupApplyTag="final" localApplyIndex="0" userFlags="0">
    <postfx_dof_override_fnumber_blend>1.000000 0.000000</postfx_dof_override_fnumber_blend>
    <postfx_dof_fnumber>64.000000 0.000000</postfx_dof_fnumber>
    <postfx_dof_max_plane_coc>0.000000 0.000000</postfx_dof_max_plane_coc>
    <postfx_dof_max_plane_start_dist>0.000000 0.000000</postfx_dof_max_plane_start_dist>
    <postfx_dof_max_plane_end_dist>10000.000000 0.000000</postfx_dof_max_plane_end_dist>
    <postfx_ptfx_dof>0.000000 0.000000</postfx_ptfx_dof>
  </modifier>
  <modifier name="viper_ndv_both" description="" groupApplyTag="final" localApplyIndex="0" userFlags="0">
    <postfx_vignette_intensity>0.000000 0.000000</postfx_vignette_intensity>
    <postfx_dof_override_fnumber_blend>1.000000 0.000000</postfx_dof_override_fnumber_blend>
    <postfx_dof_fnumber>64.000000 0.000000</postfx_dof_fnumber>
    <postfx_dof_max_plane_coc>0.000000 0.000000</postfx_dof_max_plane_coc>
    <postfx_dof_max_plane_start_dist>0.000000 0.000000</postfx_dof_max_plane_start_dist>
    <postfx_dof_max_plane_end_dist>10000.000000 0.000000</postfx_dof_max_plane_end_dist>
    <postfx_ptfx_dof>0.000000 0.000000</postfx_ptfx_dof>
  </modifier>
</timecycle_modifier_data>
"#;

/// How often the modifier is put back while Clean frame is on.
const KEEPALIVE_MS: u64 = 5000;

#[derive(Default)]
pub struct CleanFrame {
    file: Option<DataFile>,
    keepalive: Option<TaskId>,
    /// Whether this mod set the current modifier (so turning off clears only our own).
    applied: bool,
}

impl CleanFrame {
    fn ensure_loaded(&mut self, g: &Game<'_>) -> Result<()> {
        if self.file.is_none() {
            self.file = Some(g.load_data_bytes(DataFileKind::TimecycleModifiers, "viper_clean_frame.xml", TIMECYCLE_XML.as_bytes())?);
        }
        Ok(())
    }

    /// Applies `mode` now (and keeps it applied), or clears it when `mode` is `None`.
    /// `reapply` is called every few seconds with the current wish.
    pub fn set(
        &mut self,
        g: &Game<'_>,
        mode: Option<FrameMode>,
        reapply: impl FnMut(&Game<'_>) -> Option<FrameMode> + 'static,
    ) -> Result<()> {
        match mode {
            Some(m) => {
                self.ensure_loaded(g)?;
                g.set_timecycle_modifier(m.modifier())?;
                let _ = g.set_timecycle_modifier_strength(1.0);
                self.applied = true;
                if self.keepalive.is_none() {
                    let mut reapply = reapply;
                    self.keepalive = Some(g.every(KEEPALIVE_MS, move |g| match reapply(g) {
                        Some(m) => {
                            let _ = g.set_timecycle_modifier(m.modifier());
                            Ok(Flow::Continue)
                        }
                        None => Ok(Flow::Stop),
                    }));
                }
            }
            None => self.stop(g),
        }
        Ok(())
    }

    /// Stops the keep-alive and clears the modifier if this mod set it.
    pub fn stop(&mut self, g: &Game<'_>) {
        if let Some(id) = self.keepalive.take() {
            g.cancel(id);
        }
        if core::mem::take(&mut self.applied) {
            g.clear_timecycle_modifier();
        }
    }

    pub fn unload(&mut self, g: &Game<'_>) {
        self.stop(g);
        if let Some(f) = self.file.take() {
            g.unload_data_file(f);
        }
    }
}
