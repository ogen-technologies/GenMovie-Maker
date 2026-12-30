//! La piste cible est un choix de session. Les positions et les verrous
//! sont validés à nouveau par le domaine au moment de la transaction.
use super::{Session, TrackId};
use gm_core::{Action, ClipId};
use serde_json::Value;

impl Session {
    pub(super) fn select_track(&mut self, id: TrackId) -> Result<(), String> {
        self.scope().track(id).ok_or("Piste absente")?;
        if self.track != id {
            self.track = id;
            self.clip = ClipId(0);
        }
        Ok(())
    }

    pub(super) fn add_track(&mut self) -> Result<(), String> {
        let before: Vec<_> = self.scope().tracks.iter().map(|t| t.id).collect();
        self.commit(Some(Action::AddTrack), false)?;
        if let Some(track) = self.scope().tracks.iter().find(|t| !before.contains(&t.id)) {
            self.select_track(track.id)?;
        }
        Ok(())
    }

    pub(super) fn track_patch(&self, id: TrackId, payload: &Value) -> Result<Action, String> {
        let mut track = *self.scope().track(id).ok_or("Piste absente")?;
        let patch = payload["patch"]
            .as_object()
            .filter(|v| !v.is_empty())
            .ok_or("Réglages de piste manquants")?;
        for (key, value) in patch {
            let toggle = || value.as_bool().ok_or("État de piste incorrect");
            match key.as_str() {
                "hidden" => track.hidden = toggle()?,
                "muted" => track.muted = toggle()?,
                "solo" => track.solo = toggle()?,
                "locked_video" => track.locked_video = toggle()?,
                "locked_audio" => track.locked_audio = toggle()?,
                "gain" => {
                    track.gain = value
                        .as_f64()
                        .filter(|x| x.is_finite())
                        .ok_or("Gain de piste invalide")?
                }
                _ => return Err("Réglage de piste inconnu".into()),
            }
        }
        Ok(Action::SetTrack(track))
    }

    pub(super) fn split_on(&mut self, track: TrackId, frame: u64) -> Result<(), String> {
        let local = self.scope().local(frame);
        let clip = self
            .scope()
            .clips
            .iter()
            .find(|c| c.track == track && c.start < local && local < c.end)
            .ok_or("Placer la coupe à l’intérieur d’un plan de la piste cible")?
            .id;
        self.commit(Some(Action::Split(clip, frame)), false)?;
        self.track = track;
        self.clip = self
            .scope()
            .clips
            .iter()
            .find(|c| c.track == track && c.start == local)
            .map_or(ClipId(0), |c| c.id);
        Ok(())
    }

    pub(super) fn repair_track_selection(&mut self) {
        let scope = self.scope();
        if let Some(clip) = scope
            .clips
            .iter()
            .find(|c| c.id == self.clip && scope.projected(c.start, c.end).is_some())
        {
            self.track = clip.track;
        } else {
            let valid = scope.track(self.track).is_some();
            self.clip = ClipId(0);
            if !valid {
                self.track = TrackId(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn command(session: &mut Session, name: &str, data: Value) -> Value {
        let state: Value = serde_json::from_str(&session.handle(name, &data.to_string())).unwrap();
        assert_eq!(state["error"], "", "{name}: {state}");
        state
    }

    #[test]
    fn cutting_an_upper_track_never_targets_the_lower_one() {
        let mut s = Session::new();
        command(&mut s, "multitrack", json!({}));
        let v = command(&mut s, "selectTrack", json!({"id":2}));
        assert_eq!(v["selectedClip"], 0);
        let v = command(&mut s, "split", json!({"frame":80,"track":2}));
        assert_eq!(v["activeTrack"], 2);
        assert!(
            s.snapshot
                .clips
                .iter()
                .any(|c| c.track == TrackId(1) && c.start == 0 && c.end == 100)
        );
        assert!(
            s.snapshot
                .clips
                .iter()
                .any(|c| c.track == TrackId(2) && c.start == 80 && c.id == s.clip)
        );
        let v = command(&mut s, "undo", json!({}));
        assert_eq!(v["selectedClip"], 0);
        assert_eq!(v["activeTrack"], 2);
        command(
            &mut s,
            "setTrack",
            json!({"id":2,"patch":{"locked_audio":true}}),
        );
        let revision = s.snapshot.revision;
        assert!(s.dispatch("split", &json!({"frame":80})).is_err());
        assert_eq!(s.snapshot.revision, revision);
    }

    #[test]
    fn a_new_target_is_empty_until_an_explicit_edit() {
        let mut s = Session::new();
        command(&mut s, "multitrack", json!({}));
        let v = command(&mut s, "addTrack", json!({}));
        let id = v["activeTrack"].as_u64().unwrap();
        assert_eq!(v["selectedClip"], 0);
        assert!(s.dispatch("split", &json!({"frame":80})).is_err());
        command(
            &mut s,
            "insert",
            json!({"id":1,"start":30,"sourceIn":0,"duration":20}),
        );
        assert!(
            s.snapshot
                .clips
                .iter()
                .any(|c| c.track == TrackId(id) && c.start == 30 && c.end == 50)
        );
        assert!(s.dispatch("removeTrack", &json!({"id":id})).is_err());
        command(&mut s, "undo", json!({}));
        let v = command(&mut s, "removeTrack", json!({"id":id}));
        assert_eq!(v["activeTrack"], 1);
        assert_eq!(v["selectedClip"], 0);
    }
}
