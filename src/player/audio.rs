use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use crate::settings::Settings;
use super::VnPlayer;

impl VnPlayer {
    pub(super) fn open_audio_stream() -> Option<MixerDeviceSink> {
        DeviceSinkBuilder::open_default_sink().ok()
    }

    pub(super) fn create_player(stream: Option<&MixerDeviceSink>) -> Option<Player> {
        stream.map(|s| Player::connect_new(s.mixer()))
    }

    pub(super) fn append_bgm_loop(&self, path: &str) {
        if path.trim().is_empty() {
            return;
        }
        if let Some(bgm_player) = &self.bgm_player
            && let Ok(file) = std::fs::File::open(path)
            && let Ok(source) = Decoder::try_from(file)
        {
            bgm_player.append(source.repeat_infinite());
        }
    }

    pub(super) fn play_bgm_file(&mut self, audio_path: &str, settings: &Settings) {
        if let Some(sink) = &self._audio_stream {
            self.bgm_player = Some(Player::connect_new(sink.mixer()));
            self.apply_volumes(settings);
            if !audio_path.trim().is_empty() {
                self.current_bgm = Some(audio_path.to_string());
                self.append_bgm_loop(audio_path);
            } else {
                self.current_bgm = None;
            }
        }
    }

    pub(super) fn play_sfx_file(&mut self, audio_path: &str, settings: &Settings) {
        if let Some(sink) = &self._audio_stream {
            self.sfx_player = Some(Player::connect_new(sink.mixer()));
            self.apply_volumes(settings);
            if !audio_path.trim().is_empty()
                && let Ok(file) = std::fs::File::open(audio_path)
                && let Ok(source) = Decoder::try_from(file)
                && let Some(sfx) = &self.sfx_player
            {
                sfx.append(source);
            }
        }
    }

    pub(super) fn play_voice_file(&mut self, path: &str, settings: &Settings) -> Option<f32> {
        if path.trim().is_empty() {
            return None;
        }
        let file = std::fs::File::open(path).ok()?;
        let source = Decoder::try_from(file).ok()?;
        let dur_secs = source.total_duration().map(|d| d.as_secs_f32());

        if let Some(sink) = &self._audio_stream {
            let voice = Player::connect_new(sink.mixer());
            voice.set_volume(settings.volume_voice * settings.volume_master);
            voice.append(source);
            self.audio_player = Some(voice);
        }

        dur_secs
    }

    pub(super) fn apply_volumes(&self, settings: &Settings) {
        if let Some(p) = &self.bgm_player {
            p.set_volume(settings.volume_bgm * settings.volume_master);
        }
        if let Some(p) = &self.sfx_player {
            p.set_volume(settings.volume_sfx * settings.volume_master);
        }
        if let Some(p) = &self.audio_player {
            p.set_volume(settings.volume_voice * settings.volume_master);
        }
    }

    pub(super) fn pause_audio(&self) {
        if let Some(p) = &self.audio_player { p.pause(); }
        if let Some(p) = &self.bgm_player { p.pause(); }
        if let Some(p) = &self.sfx_player { p.pause(); }
    }

    pub(super) fn resume_audio(&self) {
        if let Some(p) = &self.audio_player { p.play(); }
        if let Some(p) = &self.bgm_player { p.play(); }
        if let Some(p) = &self.sfx_player { p.play(); }
    }
}
