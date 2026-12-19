//! The subtitles of a video once it is saved: the ones the site refused asked for again, a little
//! later and by themselves, the captions that stand in for a translation kept or dropped, and
//! what is still missing, to be told.

use super::*;

/// A run that saved its video, and what its subtitles were asked with.
pub(super) struct Settle<'a> {
    pub(super) exe: &'a Path,
    /// The looked-up page, as the helper reads it and as DDM does.
    pub(super) file: &'a Path,
    pub(super) info: &'a serde_json::Value,
    pub(super) progress: &'a Mutex<Progress>,
    pub(super) child: &'a Child,
    pub(super) video: &'a Path,
    pub(super) retry: Option<&'a SubsRetry>,
    /// The translations asked for, each with the captions that stand in for it.
    pub(super) originals: &'a [Original],
    /// The site those are asked of, and the ones not asked for, it was refusing them.
    pub(super) site: Option<&'a str>,
    pub(super) skipped: &'a [String],
}

/// Languages refused, each with the reason.
type Refused = Vec<(String, SubReason)>;

impl Settle<'_> {
    /// What is missing after all, from the run's `warnings`.
    pub(super) fn run(&self, warnings: &[String]) -> Vec<SubProblem> {
        let mut refused = subtitle_failures(warnings);
        if let Some(site) = self.site.filter(|_| self.skipped.is_empty()) {
            pace::answered(site, !refused.iter().any(|(c, _)| self.translated(c)));
        }
        for code in self.skipped {
            refused.push((code.clone(), SubReason::TooManyRequests));
        }
        for (code, why) in refused.iter().filter(|(c, _)| !self.translated(c)) {
            note(
                self.progress,
                format!(
                    "Subtitles in {code} couldn't be downloaded: {}",
                    english(why)
                ),
            );
        }
        let late = self.again(&mut refused);
        self.drop_stand_ins(&refused);
        self.problems(&refused, &late)
    }

    fn translated(&self, code: &str) -> bool {
        translation_url(self.info, code).is_some()
    }

    /// Ask again after a pause for the ones `refused` (a site limiting requests often gives them
    /// a little later): once, a translation twice, the second time after a longer one, unless
    /// its site refuses every one now. The ones that came are taken out of `refused` and
    /// returned.
    fn again(&self, refused: &mut Refused) -> Refused {
        let mut late = Vec::new();
        let Some(retry) = self.retry else { return late };
        let delay = subs_retry_delay();
        for (n, delay) in [delay, delay * 3].into_iter().enumerate() {
            let worth = self.skipped.is_empty() && self.site.is_none_or(pace::worth_waiting);
            let mut codes: Vec<String> = refused
                .iter()
                .map(|(c, _)| c.clone())
                .filter(|c| if self.translated(c) { worth } else { n == 0 })
                .collect();
            if codes.is_empty() {
                break;
            }
            note(
                self.progress,
                format!("Asking for the subtitles again in {} s", delay.as_secs()),
            );
            if !pause(delay, self.progress) {
                break;
            }
            let translations = codes.iter().any(|c| self.translated(c));
            let turn = match self.site.filter(|_| translations) {
                Some(site) => match pace::ask(site, self.progress) {
                    pace::Ask::Now(turn) => Some(turn),
                    // Refusing them since, as another video found: the others alone.
                    pace::Ask::Not => {
                        codes.retain(|c| !self.translated(c));
                        None
                    }
                    pace::Ask::Stopped => break,
                },
                None => None,
            };
            if codes.is_empty() {
                continue;
            }
            let ran = run(
                self.exe,
                &retry.args(&codes),
                self.file,
                self.progress,
                self.child,
                None,
            );
            drop(turn);
            let still = match ran {
                Ok(Some(r)) if r.status.as_ref().is_ok_and(|s| s.success()) => {
                    subtitle_failures(&r.warnings)
                }
                // Stopped meanwhile.
                Ok(None) => break,
                _ => continue,
            };
            if let Some(site) = self
                .site
                .filter(|_| codes.iter().any(|c| self.translated(c)))
            {
                pace::answered(site, !still.iter().any(|(c, _)| self.translated(c)));
            }
            refused.retain_mut(|(code, why)| {
                if !codes.contains(code) {
                    return true;
                }
                if let Some((_, again)) = still.iter().find(|(c, _)| c == code) {
                    *why = again.clone();
                    return true;
                }
                let which = if n == 0 { "second" } else { "third" };
                note(
                    self.progress,
                    format!("Subtitles in {code} came on the {which} try"),
                );
                late.push((code.clone(), why.clone()));
                false
            });
        }
        late
    }

    /// The captions asked for only to stand in for a translation that came after all, removed
    /// (they stay when they are inside the video).
    fn drop_stand_ins(&self, refused: &Refused) {
        if self.retry.is_some_and(|r| r.embed) {
            return;
        }
        let stands_in = |original: &str| {
            self.originals
                .iter()
                .any(|o| o.original == original && refused.iter().any(|(c, _)| *c == o.translated))
        };
        for o in self.originals.iter().filter(|o| !stands_in(&o.original)) {
            drop_side_file(self.video, &o.original);
        }
    }

    /// What to tell of: each translation still `refused` and what was saved instead, each other
    /// language refused, and the ones that came `late`, when they were to be inside the video.
    fn problems(&self, refused: &Refused, late: &Refused) -> Vec<SubProblem> {
        let mut out = Vec::new();
        let is_refused = |code: &str| refused.iter().any(|(c, _)| c == code);
        for (code, why) in refused {
            let stand_in = self.originals.iter().find(|o| o.translated == *code);
            let translated = self.translated(code);
            // Captions asked for only to stand in, refused themselves: told with the
            // translation.
            if !translated && self.originals.iter().any(|o| o.original == *code) {
                continue;
            }
            let instead = stand_in
                .filter(|o| !is_refused(&o.original))
                .map(|o| (o.original.as_str(), sub_name(self.info, &o.original)));
            if translated {
                note(
                    self.progress,
                    match &instead {
                        Some((original, _)) => format!(
                            "The site refused its translation of the subtitles into {code}; the ones in {original} were saved instead"
                        ),
                        None => {
                            format!("The site refused its translation of the subtitles into {code}")
                        }
                    },
                );
            }
            out.push(SubProblem {
                code: code.clone(),
                name: sub_name(self.info, code),
                reason: if translated {
                    SubReason::Translation
                } else {
                    why.clone()
                },
                beside: false,
                instead: instead.map(|(_, name)| name),
            });
        }
        // Asked into the video, they're beside it now.
        if self.retry.is_some_and(|r| r.embed) {
            let wanted = |code: &str| !self.originals.iter().any(|o| o.original == code);
            out.extend(
                late.iter()
                    .filter(|(code, _)| wanted(code))
                    .map(|(code, why)| SubProblem {
                        code: code.clone(),
                        name: sub_name(self.info, code),
                        reason: why.clone(),
                        beside: true,
                        instead: None,
                    }),
            );
        }
        out
    }
}
