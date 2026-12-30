use super::*;
use gm_core::Action;

pub(super) struct CheckedFrame {
    session: u64,
    revision: u64,
    frame: u64,
    assets: Vec<(Asset, bool)>,
}

pub(super) struct SizeQuery {
    session: u64,
    revision: u64,
    asset: Asset,
    size: Option<[u32; 2]>,
}

impl Session {
    pub(super) fn suggest_format(&mut self, id: AssetId) -> Result<(), String> {
        let asset = self
            .snapshot
            .assets
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or("Original inconnu")?;
        let Some(path) = asset.path.clone() else {
            return Ok(());
        };
        let session = self.controller.session();
        let revision = self.snapshot.revision;
        let format = self.snapshot.format;
        if let Some(task) = &self.size_query {
            task.stop();
            self.next_size = Some((id, revision));
            return Ok(());
        }
        self.size_query = Some(Task::spawn(move |cancel, _| {
            let (found, size) = gm_media::probe_with_size(&path, &format, asset.hdr, cancel)
                .map_err(String::from)?;
            if found.frames != asset.frames
                || found.has_audio != asset.has_audio
                || found.hdr != asset.hdr
                || (asset.fingerprint.is_some() && found.fingerprint != asset.fingerprint)
            {
                return Err("Original modifié".into());
            }
            Ok(SizeQuery {
                session,
                revision,
                asset,
                size,
            })
        }));
        Ok(())
    }

    fn poll_originals(&mut self) -> bool {
        let session = self.controller.session();
        let mut changed = false;
        if let Some(Ok(check)) = Task::take(&mut self.offline_query)
            && check.session == session
            && check.revision == self.snapshot.revision
        {
            for (asset, missing) in check.assets {
                if missing {
                    if check.frame == self.frame && self.serial == 0 {
                        self.offline_id = Some(asset.id)
                    }
                    self.missing.insert(asset.id, asset);
                } else if self.missing.get(&asset.id) == Some(&asset) {
                    self.missing.remove(&asset.id);
                    self.auxiliary_update |= self.bin.request(&asset);
                }
            }
            self.assets_update = true;
            changed = true;
        }
        // Un échec du décodeur ne suffit pas à conclure que le fichier est
        // absent. Recontrôler seulement les médias réellement utilisés.
        if self.offline_query.is_none()
            && let Some(frame) = self.offline_frame.take()
        {
            let p = self.snapshot.clone();
            self.offline_query = Some(Task::spawn(move |cancel, _| {
                let plan = p.plan(frame)?;
                let ids: std::collections::BTreeSet<_> = plan
                    .video
                    .iter()
                    .map(|l| l.asset)
                    .chain(plan.audio.iter().map(|a| a.asset))
                    .chain(plan.asset)
                    .collect();
                let mut assets = Vec::new();
                for a in p
                    .assets
                    .iter()
                    .filter(|a| a.path.is_some() && ids.contains(&a.id))
                {
                    let missing = gm_media::check_original(a, cancel).is_err();
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        return Err("Contrôle interrompu".into());
                    }
                    assets.push((a.clone(), missing));
                }
                Ok(CheckedFrame {
                    session,
                    frame,
                    revision: p.revision,
                    assets,
                })
            }));
        }
        changed
    }

    pub(super) fn cache_dir() -> Result<PathBuf, String> {
        Ok(std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")))
            .ok_or("Dossier du cache indisponible")?
            .join("genmovie-maker/proxies"))
    }
    pub(super) fn start_portable(&mut self, dir: PathBuf) -> Result<(), String> {
        if self.portable.is_some() {
            return Err("Une copie est déjà en cours".into());
        }
        let p = self.snapshot.clone();
        self.status = Notice::CreatingCopy(p.revision);
        self.portable = Some(Task::spawn(move |cancel, _| {
            gm_store::copy_portable(&dir, &p, cancel)?;
            Ok(dir)
        }));
        Ok(())
    }

    pub(super) fn start_import(
        &mut self,
        path: PathBuf,
        allow_hdr: bool,
        relink: Option<AssetId>,
        track: TrackId,
        placement: Placement,
    ) -> Result<(), String> {
        if self.read_only() {
            return Err("Import impossible en lecture seule".into());
        }
        if self.importing.is_some() {
            return Err("Analyse de média déjà en cours".into());
        }
        if relink.is_none() {
            if !self.chain.is_empty() {
                return Err("Revenir au montage principal pour importer un nouveau média".into());
            }
            self.snapshot.track(track).ok_or("Piste absente")?;
        }
        let format = self.snapshot.format;
        self.status = Notice::Analysing(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        );
        let task = Task::spawn(move |cancel, _| {
            match gm_media::probe_with_size(&path, &format, allow_hdr, cancel) {
                Ok((asset, size)) => Ok(ImportOutcome::Ready(asset, size)),
                Err(gm_media::ImportError::ConvertHdr) => Ok(ImportOutcome::ConfirmHdr),
                Err(gm_media::ImportError::Other(e)) => Err(e),
            }
        });
        self.importing = Some(Import {
            session: self.controller.session(),
            revision: self.snapshot.revision,
            relink,
            track,
            placement,
            task: Some(task),
        });
        Ok(())
    }
    pub(super) fn start_proxy(&mut self, id: AssetId) -> Result<(), String> {
        if self.proxy.is_some() {
            return Err("Génération d’un proxy déjà en cours".into());
        }
        let cache = Self::cache_dir()?;
        let p = self.snapshot.clone();
        let task = Task::spawn(move |cancel, _| gm_media::proxy::prepare(&p, id, &cache, cancel));
        self.proxy = Some(Proxy {
            asset: id,
            session: self.controller.session(),
            task: Some(task),
        });
        self.status = Notice::CreatingProxy;
        self.auxiliary_update = true;
        Ok(())
    }
    fn finish_import(
        &mut self,
        asset: Asset,
        size: Option<[u32; 2]>,
        id: Option<AssetId>,
        track: TrackId,
        placement: Placement,
    ) -> Result<(), String> {
        let p = &self.snapshot;
        let suggested = size.filter(|d| {
            p.clips.is_empty()
                && p.titles.is_empty()
                && p.instances.is_empty()
                && *d != [p.format.width, p.format.height]
        });
        let name = asset.name.clone();
        let identity = id.unwrap_or(AssetId(p.next_id));
        if let Some(id) = id {
            self.commit(Some(Action::Relink(id, asset)), false)?;
            if let Some(current) = self.snapshot.assets.iter().find(|a| a.id == id)
                && self.missing.get(&id) == Some(current)
            {
                self.missing.remove(&id);
                self.bin.request(current);
                self.assets_update = true;
                self.auxiliary_update = true;
            }
            self.status = Notice::Found(name);
        } else if matches!(placement, Placement::Bin) {
            self.commit(Some(Action::Import(asset)), false)?;
            self.status = Notice::InBin(name);
        } else {
            let start = if let Placement::At(frame) = placement {
                frame
            } else {
                self.snapshot
                    .clips
                    .iter()
                    .filter(|c| c.track == track)
                    .map(|c| c.end)
                    .max()
                    .unwrap_or(0)
            };
            let id = identity;
            let length = asset.frames;
            self.commit(
                Some(Action::OnTrack(
                    track,
                    Box::new(Action::Group(vec![
                        Action::Import(asset),
                        Action::Insert(id, start, 0, length),
                    ])),
                )),
                false,
            )?;
            if self.track == track
                && let Some(c) = self
                    .snapshot
                    .clips
                    .iter()
                    .find(|c| c.track == track && c.start == start)
            {
                self.clip = c.id;
                self.seek(start)?;
            }
            let n = self
                .snapshot
                .tracks
                .iter()
                .position(|t| t.id == track)
                .unwrap_or_default()
                + 1;
            self.status = Notice::Imported(n, name, suggested);
        }
        if let Some(size) = size {
            self.source_sizes.insert(identity, size);
            self.assets_update = true;
        }
        Ok(())
    }
    pub(super) fn poll_jobs(&mut self) -> Result<bool, String> {
        let mut changed = false;
        if let Some(result) = Task::take(&mut self.indexing) {
            let (asset, info) = result?;
            if !self.snapshot.assets.contains(&asset) {
                return Err("Le média a changé pendant l’indexation".into());
            }
            self.index_info = Some(info);
            self.status = Notice::Indexed;
            changed = true;
        }
        if let Some(result) = Task::take(&mut self.captions) {
            result?;
            self.status = Notice::WroteSrt;
            changed = true;
        }
        if let Some(result) = Task::take(&mut self.portable) {
            self.status = Notice::Copied(result?.display().to_string());
            changed = true;
        }
        changed |= self.renders.poll(&mut self.status)?;
        if let Some(job) = &mut self.importing
            && let Some(result) = Task::take(&mut job.task)
        {
            let current =
                job.session == self.controller.session() && job.revision == self.snapshot.revision;
            let id = job.relink;
            let track = job.track;
            let placement = job.placement;
            self.importing = None;
            self.status = Notice::Analysed;
            if !current {
                self.error_code = "stale_import";
                return Err(
                    "Montage modifié durant l’analyse. Relancer l’import sur la révision actuelle."
                        .into(),
                );
            }
            if result.is_err() {
                self.error_code = if id.is_some() {
                    "relink_failed"
                } else {
                    "import_failed"
                };
            }
            match result? {
                ImportOutcome::Ready(media, size) => self
                    .finish_import(media, size, id, track, placement)
                    .inspect_err(|_| {
                        if id.is_some() && self.error_code.is_empty() {
                            self.error_code = "relink_failed";
                        }
                    })?,
                ImportOutcome::ConfirmHdr => {
                    self.error_code = "convert_hdr";
                    return Err(gm_media::ImportError::ConvertHdr.to_string());
                }
            }
            changed = true;
        }
        if let Some(job) = &mut self.proxy
            && let Some(result) = Task::take(&mut job.task)
        {
            let current = job.session == self.controller.session();
            self.proxy = None;
            self.auxiliary_update = true;
            let asset = result?;
            if !current
                || !self.snapshot.assets.iter().any(|a| {
                    a.id == asset.id && gm_media::proxy::fresh(a, &asset, &self.snapshot.format)
                })
            {
                return Err("Le proxy a été créé pour un média périmé".into());
            }
            self.proxies.insert(asset.id, asset);
            self.status = Notice::Proxy;
            changed = true;
        }
        if let Some(Ok(query)) = Task::take(&mut self.size_query)
            && query.session == self.controller.session()
            && self.snapshot.assets.contains(&query.asset)
            && let Some(size) = query.size
        {
            self.source_sizes.insert(query.asset.id, size);
            self.assets_update = true;
            changed = true;
            if query.revision == self.snapshot.revision
                && size != [self.snapshot.format.width, self.snapshot.format.height]
            {
                self.format_offer =
                    Some(json!({"session":query.session,"revision":query.revision,"size":size}));
            }
        }
        if self.size_query.is_none()
            && let Some((id, revision)) = self.next_size.take()
            && self.snapshot.revision == revision
        {
            self.suggest_format(id)?;
        }
        changed |= self.poll_originals();
        changed |= self.poll_bin();
        Ok(changed)
    }
}
