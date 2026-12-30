//! La règle et le graphe partagent la tête programme. Le jeton de la pression
//! reste fixe pendant le geste, alors que chaque demande a son propre numéro.
use super::*;
use crate::work::{Bounds, preview_ahead};

#[derive(Clone, Copy)]
pub(super) struct Scrub {
    token: u64,
    origin: u64,
}

impl Session {
    pub(super) fn set_acceleration(&mut self, enabled: bool) -> Result<(), String> {
        if !self.preview.set_pairing(enabled) || (self.opening() && self.request.request == 0) {
            return Ok(());
        }
        // Une nouvelle génération neutralise aussi une réponse ancienne
        // après deux bascules rapides. Garder la surface publiée en attendant
        // le remplacement et ne pas modifier la tête, l'horloge ni le geste.
        if self.scrub.is_some() {
            self.schedule_for(PreviewIntent::Scrub, true)
        } else {
            self.schedule(true)
        }
    }

    pub(super) fn begin_scrub(&mut self, frame: u64) -> Result<(), String> {
        let origin = self.frame;
        // Arrêter l'horloge une seule fois. Ni le déplacement, ni la sortie
        // du geste ne doivent lancer de décodeur audio ou rétablir la boucle.
        self.stop_for_seek();
        self.scrub = None;
        self.frame = frame.min(self.snapshot.format.frames - 1);
        self.schedule_for(PreviewIntent::Scrub, true)?;
        self.scrub = Some(Scrub {
            token: self.request.request,
            origin,
        });
        Ok(())
    }

    pub(super) fn scrub(
        &mut self,
        token: u64,
        frame: Option<u64>,
        finish: bool,
    ) -> Result<(), String> {
        // Un relâchement tardif après Échap, un raccourci de transport, une
        // édition ou un changement de projet n'a aucun droit sur la tête.
        let Some(active) = self.scrub.filter(|g| g.token == token) else {
            return Ok(());
        };
        let Some(frame) = frame else {
            return self.seek(active.origin);
        };
        let frame = frame.min(self.snapshot.format.frames - 1);
        if finish {
            // Toujours redécoder l'original, même si le proxy déjà publié
            // représente exactement cette image.
            return self.seek(frame);
        }
        if self.frame == frame {
            return Ok(());
        }
        self.frame = frame;
        self.schedule_for(PreviewIntent::Scrub, false)
    }

    /// La surface reste celle du dernier calcul exact. Ne jamais promouvoir
    /// un proxy, un geste ou une réponse de lecture au rang de référence.
    pub(super) fn can_keep_surface(&self, receipt: &gm_core::Applied) -> bool {
        self.serial != 0
            && self.serial == self.request.request
            && self.request.session == self.controller.session()
            && self.request.revision == self.snapshot.revision
            && self.request.revision.checked_add(1) == Some(receipt.revision)
            && self.program_frame == self.frame
            && self.request.frame == self.frame
            && self.program_intent == PreviewIntent::Exact
            && self.request.intent == PreviewIntent::Exact
            && !self.provisional_request
            && !self.using_proxy
            && self.mix.is_none()
            && !self.variant_preview
            && self.scrub.is_none()
            && self.scope_mode == 0
            && !receipt.affects(self.frame)
    }

    pub(super) fn schedule(&mut self, invalidate: bool) -> Result<(), String> {
        self.scrub = None;
        let intent = if self.playback.is_some() {
            PreviewIntent::Playback
        } else {
            PreviewIntent::Exact
        };
        self.schedule_for(intent, invalidate)
    }

    fn bounds(&self) -> Bounds {
        match self.playback.as_ref() {
            Some(p) if p.reverse() => Bounds {
                first: 0,
                end: p.start + 1,
                reverse: true,
            },
            Some(p) => Bounds {
                first: p.start,
                end: p.end,
                reverse: false,
            },
            None => Bounds {
                first: 0,
                end: self.snapshot.format.frames,
                reverse: false,
            },
        }
    }

    fn schedule_for(&mut self, intent: PreviewIntent, invalidate: bool) -> Result<(), String> {
        self.offline_id = None;
        let session = self.controller.session();
        let revision = self.snapshot.revision;
        let bounds = self.bounds();
        let reset = invalidate
            || self.request.session != session
            || self.request.revision != revision
            || self.request.intent != intent
            || self.request.bounds != bounds;
        let epoch = self.request.epoch + u64::from(reset);
        let playback = intent == PreviewIntent::Playback;
        if reset || !playback {
            self.original_serial = 0;
        }
        let mut frame = self.frame;
        let ahead = if playback {
            preview_ahead(self.snapshot.output_format(), self.preview.allows_pair())
        } else {
            0
        };
        for _ in 0..=ahead {
            if !bounds.contains(frame) {
                break;
            }
            // La lecture avance sa fenêtre. Les autres modes remplacent
            // entièrement le travail en cours, même au sein d'un même geste.
            if reset || !playback || bounds.future(self.request.frame, frame) {
                let plan = match self.presented_project().plan(frame) {
                    Ok(plan) => plan,
                    Err(error) => {
                        self.invalidate_preview();
                        return Err(error);
                    }
                };
                if intent == PreviewIntent::Exact
                    && !self.missing.is_empty()
                    && plan
                        .video
                        .iter()
                        .any(|layer| self.missing.contains_key(&layer.asset))
                {
                    self.offline_frame = Some(frame);
                }
                let stamp = Stamp {
                    session,
                    revision,
                    epoch,
                    request: self.request.request + 1,
                    frame,
                    intent,
                    bounds,
                };
                let proxies = if intent.allows_proxy() && !self.proxies.is_empty() {
                    plan.video
                        .iter()
                        .filter_map(|layer| self.proxies.get(&layer.asset).cloned())
                        .collect()
                } else {
                    Vec::new()
                };
                self.provisional_request = self.gesture.is_some();
                self.request = stamp;
                self.preview.schedule(
                    stamp,
                    self.snapshot.clone(),
                    plan,
                    proxies,
                    self.scope_mode,
                    self.variant_preview && !playback,
                );
            }
            if bounds.reverse {
                let Some(previous) = frame.checked_sub(1) else {
                    break;
                };
                frame = previous;
            } else {
                frame += 1;
            }
        }
        Ok(())
    }

    pub(super) fn invalidate_preview(&mut self) {
        self.request.epoch += 1;
        self.preview.invalidate();
        self.serial = 0;
        self.mix = None;
        self.original_serial = 0;
        self.scope_serial = 0;
        self.using_proxy = false;
        self.preview_ms = 0.;
    }

    pub(super) fn poll_preview(&mut self) -> bool {
        let wanted = Stamp {
            session: self.controller.session(),
            revision: self.snapshot.revision,
            frame: self.frame,
            bounds: self.bounds(),
            ..self.request
        };
        let Some(result) = self.preview.take_due(wanted) else {
            return false;
        };
        if result.stamp.request <= self.accepted {
            return false;
        }
        self.accepted = result.stamp.request;
        #[cfg(feature = "native-validation")]
        let received_us = result.submitted.elapsed().as_micros();
        match result.pixels {
            Ok(pixels) => {
                let f = self.snapshot.output_format();
                self.mix = if let Some(pair) = result.pair {
                    if !ffi::publish_pair(
                        result.stamp.request,
                        result.stamp.frame,
                        [f.width, f.height],
                        pair.weight,
                        &pixels,
                        &pair.upper,
                        &pair.overlay,
                    ) {
                        if let Err(error) = self.set_acceleration(false) {
                            self.error = error;
                        }
                        return true;
                    }
                    Some(pair.weight)
                } else {
                    if !ffi::publish_program(
                        result.stamp.request,
                        result.stamp.frame,
                        f.width,
                        f.height,
                        &pixels,
                    ) {
                        self.stop_for_seek();
                        self.preview.invalidate();
                        self.error = "Mémoire insuffisante pour l’image programme.".into();
                        return true;
                    }
                    None
                };
                if self.variant_preview
                    && let Some(view) = result.original
                {
                    ffi::publish(u64::MAX - 2, view.width, view.height, &view.pixels);
                    self.original_serial = result.stamp.request;
                }
                self.serial = result.stamp.request;
                self.program_frame = result.stamp.frame;
                self.program_intent = result.stamp.intent;
                let elapsed = result.submitted.elapsed();
                self.preview_ms = elapsed.as_secs_f64() * 1000.;
                #[cfg(feature = "native-validation")]
                result
                    .timing
                    .report(result.stamp, received_us, elapsed.as_micros());
                if let Some(chart) = result.chart {
                    ffi::publish(u64::MAX - 1, 384, 256, &chart);
                    self.scope_frame = result.stamp.frame;
                    self.scope_serial = self.serial;
                }
                self.using_proxy = result.used_proxy;
                // L'image du bon contexte a été acceptée et publiée. Le
                // prochain cycle de transport pourra commencer à avancer.
                self.range_picture_published(result.stamp);
            }
            Err(error) => {
                self.stop_for_seek();
                self.offline_frame = Some(result.stamp.frame);
                self.invalidate_preview();
                self.error = error;
            }
        }
        true
    }

    pub(super) fn preview_state(&self, state: &mut Value) {
        // QML fusionne les propriétés une à une. Un seul objet identifie
        // le fond, les deux textures associées et le poids du mélange.
        state["programSurface"] = json!({"serial":self.serial, "weight":self.mix});
        state["scrubToken"] = json!(self.scrub.map_or(0, |g| g.token));
        state["previewEpoch"] = json!(self.request.epoch);
        state["previewRequest"] = json!(self.request.request);
        state["previewIntent"] = json!(self.request.intent);
        state["programIntent"] = if self.serial > 0 {
            json!(self.program_intent)
        } else {
            json!("")
        };
        state["previewMs"] = if self.serial > 0 {
            json!(self.preview_ms)
        } else {
            json!(0)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_switch_preserves_surface_and_scrub_and_expires_both_generations()
    -> Result<(), String> {
        let mut s = Session::new();
        s.serial = s.request.request;
        let previous = s.serial;
        s.dispatch("reverse", &json!({}))?;
        s.dispatch("accelerate", &json!({"available":true}))?;
        let pending = s.request;
        assert!(pending.bounds.reverse && s.mix.is_none());
        s.dispatch("accelerate", &json!({"available":false}))?;
        let cpu = s.request;
        assert!(cpu.epoch > pending.epoch);
        assert_eq!(s.serial, previous);
        assert!(cpu.bounds.reverse && s.playback.is_some());
        s.dispatch("accelerate", &json!({"available":true}))?;
        assert!(s.request.epoch > cpu.epoch);
        assert!(!s.request.accepts(pending));
        let latest = s.request;
        s.dispatch("accelerate", &json!({"available":true}))?;
        assert_eq!(s.request, latest);
        s.mix = Some(0.45);
        s.dispatch("accelerate", &json!({"available":false}))?;
        assert_eq!(
            s.view()["programSurface"],
            json!({"serial":previous,"weight":0.45})
        );
        s.begin_scrub(25)?;
        let token = s.request.request;
        s.set_acceleration(true)?;
        assert_eq!(s.request.intent, PreviewIntent::Scrub);
        s.scrub(token, Some(40), true)?;
        assert_eq!(s.frame, 40);
        assert_eq!(s.request.intent, PreviewIntent::Exact);
        Ok(())
    }

    #[test]
    fn scrub_stops_the_clock_and_release_always_requests_the_original() -> Result<(), String> {
        let mut session = Session::new();
        session.dispatch("reverse", &json!({}))?;
        assert_eq!(session.request.intent, PreviewIntent::Playback);
        assert_eq!(session.request.bounds.end, session.frame + 1);
        let rev = session.snapshot.revision;
        session.dispatch("beginScrub", &json!({"frame":20}))?;
        let first = session.request;
        let token = session.view()["scrubToken"].as_u64().unwrap();
        assert!(token > 0 && session.playback.is_none());
        assert_eq!(first.intent, PreviewIntent::Scrub);
        assert_eq!(first.bounds.end, session.snapshot.format.frames);
        assert!(!first.bounds.reverse);
        for n in [30, 180, 51, 20] {
            session.dispatch("scrub", &json!({"frame":n,"token":token}))?;
            assert_eq!(session.request.epoch, first.epoch);
            assert_eq!(session.request.frame, n);
            assert!(!session.request.accepts(first));
        }
        let before = session.request;
        session.dispatch("scrub", &json!({"frame":20,"token":token}))?;
        assert_eq!(session.request, before);
        session.dispatch("endScrub", &json!({"frame":20,"token":token}))?;
        assert!(!session.request.accepts(before));
        assert_eq!(session.request.frame, before.frame);
        assert!(session.request.epoch > before.epoch);
        let state = session.view();
        assert_eq!(state["scrubToken"], 0);
        assert_eq!(state["previewIntent"], "exact");
        assert_eq!(session.snapshot.revision, rev);
        assert!(!session.advance()?);
        Ok(())
    }

    #[test]
    fn cancellation_and_external_commands_invalidate_old_pointer_events() -> Result<(), String> {
        let mut session = Session::new();
        session.seek(27)?;
        session.begin_scrub(u64::MAX)?;
        assert_eq!(session.frame, session.snapshot.format.frames - 1);
        let token = session.request.request;
        session.dispatch("cancelScrub", &json!({"token":token}))?;
        assert_eq!(session.frame, 27);
        assert_eq!(session.request.intent, PreviewIntent::Exact);
        let exact = session.request;
        session.dispatch("endScrub", &json!({"token":token,"frame":77}))?;
        assert_eq!(session.request, exact);
        session.begin_scrub(9)?;
        let second = session.request.request;
        session.dispatch("cancelScrub", &json!({"token":token}))?;
        assert_eq!(session.frame, 9);
        session.dispatch("step", &json!({"delta":1}))?;
        session.dispatch("scrub", &json!({"token":second,"frame":52}))?;
        assert_eq!(session.frame, 10);
        session.begin_scrub(33)?;
        let third = session.request.request;
        session.dispatch("multitrack", &json!({}))?;
        let expected = session.request;
        session.dispatch("endScrub", &json!({"token":third,"frame":13}))?;
        assert_eq!(session.request, expected);
        assert_eq!(session.frame, 50);
        assert!(session.scrub.is_none());
        Ok(())
    }
    #[test]
    fn exact_surface_survives_rename_and_history_but_never_a_staged_gesture() -> Result<(), String>
    {
        let mut s = Session::new();
        // Simuler le reçu de la dernière requête exacte sans créer de fenêtre.
        let original = s.request.request;
        s.serial = original;
        s.program_frame = s.frame;
        s.program_intent = PreviewIntent::Exact;
        s.dispatch("rename", &json!({"name":"Prise 2"}))?;
        assert_eq!(s.request.request, original);
        assert_eq!(s.request.revision, s.snapshot.revision);
        s.dispatch("undo", &json!({}))?;
        s.dispatch("redo", &json!({}))?;
        assert_eq!(s.request.request, original);
        s.provisional_request = true;
        s.dispatch("undo", &json!({}))?;
        assert!(s.request.request > original);
        Ok(())
    }
}
