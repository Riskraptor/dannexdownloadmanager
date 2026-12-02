use super::episode::*;
use super::*;
use std::path::PathBuf;

fn e(s: u32, ep: u32) -> Option<Episode> {
    Some(Episode::new(s, ep))
}
fn d(s: u32, ep: u32, last: u32) -> Option<Episode> {
    Some(Episode {
        season: s,
        episode: ep,
        last,
    })
}
fn ep(p: &str) -> Option<Episode> {
    episode(Path::new(p))
}
fn files(names: &[(&str, u64)]) -> Vec<FileEntry> {
    names
        .iter()
        .map(|(n, s)| FileEntry {
            path: PathBuf::from(n),
            size: *s,
            padding: false,
        })
        .collect()
}

#[test]
fn episodes_are_read_as_releases_name_them() {
    assert_eq!(ep("Show.Name.S01E02.1080p.WEB.x264.mkv"), e(1, 2));
    assert_eq!(ep("show name s2e10 720p.mp4"), e(2, 10));
    assert_eq!(ep("Show S03 E04.mkv"), e(3, 4));
    assert_eq!(ep("Show.S01.E05.mkv"), e(1, 5));
    assert_eq!(ep("Show.S01E01E02.mkv"), d(1, 1, 2));
    assert_eq!(ep("Show.S01E01-E02.mkv"), d(1, 1, 2));
    assert_eq!(ep("Show 1x02 Title.avi"), e(1, 2));
    assert_eq!(ep("Show - 2x13 - Title.mkv"), e(2, 13));
    assert_eq!(ep("Season 2/Episode 3.mkv"), e(2, 3));
    assert_eq!(ep("Show/Season 04/Show Ep 07.mp4"), e(4, 7));
    assert_eq!(ep("Show/S02/E05 - Title.mkv"), e(2, 5));
    assert_eq!(ep("[Group] Anime Name - 07 [1080p].mkv"), e(1, 7));
    assert_eq!(ep("[Group] Anime Name - 112v2 [720p].mkv"), e(1, 112));
    assert_eq!(ep("Documentary Part 3.mp4"), e(1, 3));
    // Not episodes: a size, a codec, a year, a film.
    assert_eq!(ep("Movie.2019.1920x1080.x264.mkv"), None);
    assert_eq!(ep("Movie (2021) 1080p.mkv"), None);
    assert_eq!(ep("Movie - 2160p.mkv"), None);
    assert_eq!(ep("Big Buck Bunny.mp4"), None);
}

/// The shapes of real releases (Sonarr's public parser cases, with invented names).
#[test]
fn the_shapes_of_real_releases() {
    // Season and episode, however written.
    assert_eq!(
        ep("Lantern.Hollow.S010E16.720p.HDTV.X264-GRP.mkv"),
        e(10, 16)
    );
    assert_eq!(
        ep("Lantern Hollow s12 e43 1080p HDTV AAC H264.mkv"),
        e(12, 43)
    );
    assert_eq!(ep("Lantern.Hollow.S15.E06.City.Lights.mkv"), e(15, 6));
    assert_eq!(
        ep("Lantern.Hollow.S01.E.01.English.1080p.BluRay.mkv"),
        e(1, 1)
    );
    assert_eq!(ep("Lantern Hollow S1-E1-WEB-DL-1080p.mkv"), e(1, 1));
    assert_eq!(
        ep("Lantern.Hollow.S01.Ep06.1080p.BluRay.DTS.x264.mkv"),
        e(1, 6)
    );
    assert_eq!(ep("Lantern.Hollow.S01EP01.English.1080p.mkv"), e(1, 1));
    assert_eq!(ep("Lantern Hollow Season 01 Episode 05 720p.mkv"), e(1, 5));
    assert_eq!(
        ep("Lantern Hollow - Season 1 - Episode 01 (1080p).avi"),
        e(1, 1)
    );
    assert_eq!(ep("Lantern Hollow [1x05] Episode Title.mkv"), e(1, 5));
    assert_eq!(ep("Lantern Hollow [S01E05] Episode Title.mkv"), e(1, 5));
    assert_eq!(ep("Lantern Hollow - S2016E231.mkv"), e(2016, 231));
    assert_eq!(ep("[Group] Lantern Hollow - 0x01 [720p].mkv"), e(0, 1));
    assert_eq!(
        ep("[Group] Lantern Hollow - S02E01v2 (WEB 1080p).mkv"),
        e(2, 1)
    );
    // Numbers after the episode aren't episodes.
    assert_eq!(ep("Lantern Hollow S02E01 1920x910.mkv"), e(2, 1));
    assert_eq!(ep("Lantern Hollow - S01E09 - Debate 109.mkv"), e(1, 9));
    assert_eq!(ep("Lantern Hollow - S01E01 - Day 100 [SDTV].mkv"), e(1, 1));
    assert_eq!(ep("Lantern.Hollow.S05E01.720p.5.1Ch.BluRay.mkv"), e(5, 1));
    assert_eq!(ep("Lantern.Hollow.S01E01.1080p.WEB.H264-GRP.mkv"), e(1, 1));
    assert_eq!(ep("Lantern.Hollow.S01E01-1080p.WEB.mkv"), e(1, 1));
    // Doubles and ranges.
    assert_eq!(ep("S02E04E05.720p.BluRay-GRP.mkv"), d(2, 4, 5));
    assert_eq!(ep("S03E01.S03E02.720p.HDTV.X264-GRP.mkv"), d(3, 1, 2));
    assert_eq!(ep("Lantern Hollow S01e01 e02 1080i DD5 1.mkv"), d(1, 1, 2));
    assert_eq!(ep("Lantern.Hollow.S05E01-02.720p.BluRay.mkv"), d(5, 1, 2));
    assert_eq!(ep("S01E01-E03 - Episode Title.HDTV-720p.mkv"), d(1, 1, 3));
    assert_eq!(ep("S02E03-04-05.720p.BluRay-GRP.mkv"), d(2, 3, 5));
    assert_eq!(ep("Lantern.Hollow.S01E91-E100.mkv"), d(1, 91, 100));
    assert_eq!(
        ep("Lantern Hollow.S6.E1.E2.Episode Name.1080p.mkv"),
        d(6, 1, 2)
    );
    assert_eq!(
        ep("Lantern Hollow Season 01 Episode 05-06 720p.mkv"),
        d(1, 5, 6)
    );
    assert_eq!(ep("1x01-x03 - Episode Title.HDTV-720p.mkv"), d(1, 1, 3));
    assert_eq!(ep("Lantern.Hollow.2x04.2x05.720p.BluRay.mkv"), d(2, 4, 5));
    assert_eq!(ep("2x04x05.720p.BluRay-GRP.mkv"), d(2, 4, 5));
    assert_eq!(
        ep("Lantern Hollow - [02x01-02] - Episode 1.mkv"),
        d(2, 1, 2)
    );
    // Other languages.
    assert_eq!(
        ep("Lantern Hollow - Temporada 2 [HDTV 720p][Cap.201][AC3 5.1].mkv"),
        e(2, 1)
    );
    assert_eq!(
        ep("Lantern Hollow - Temporada 1 [HDTV][Cap.1901].mkv"),
        e(19, 1)
    );
    assert_eq!(ep("Lantern Hollow/Staffel 3/Folge 7.mkv"), e(3, 7));
    assert_eq!(ep("Lantern Hollow/Saison 2/Épisode 4.mkv"), e(2, 4));
    assert_eq!(ep("Lantern Hollow/Сезон 2/Серия 05.mkv"), e(2, 5));
    assert_eq!(ep("[字幕组] 灯笼谷 第2季 第05集 [1080p].mp4"), e(2, 5));
    assert_eq!(ep("[字幕組] ランタン 第12話 [1080p].mkv"), e(1, 12));
    // Fansub anime.
    assert_eq!(ep("[SubGroup] Lantern Hollow - 33 [720p].mkv"), e(1, 33));
    assert_eq!(ep("[Group] Lantern Hollow - 23 [5396CA24].mkv"), e(1, 23));
    assert_eq!(
        ep("[Group]_Lantern_Hollow_07_(1280x720_x264-AAC)_[6B7FD717].mkv"),
        e(1, 7)
    );
    assert_eq!(
        ep("[Group].Lantern.Hollow.-.09.1280x720.10bit.AAC.[24CCE81D].mkv"),
        e(1, 9)
    );
    assert_eq!(
        ep("[Group]Lantern_Hollow-01[1280x720][122E6EF8].mkv"),
        e(1, 1)
    );
    assert_eq!(ep("Lantern Hollow - 001 - The First Lantern.mkv"), e(1, 1));
    assert_eq!(
        ep("Lantern Hollow - 031 - The Resolution [Group].avi"),
        e(1, 31)
    );
    assert_eq!(ep("[Group] Lantern Hollow Ep01 (D2201EC5).mkv"), e(1, 1));
    assert_eq!(
        ep("Lantern Hollow Episode 56 [VOSTFR V2][720p][AAC].mkv"),
        e(1, 56)
    );
    assert_eq!(
        ep("[Group] Lantern Hollow #957 (1280x720 x264 AAC).mp4"),
        e(1, 957)
    );
    assert_eq!(ep("[Group] Lantern Hollow - 09v2 [720p][AAC].mkv"), e(1, 9));
    assert_eq!(
        ep("Lantern_Hollow_2_[01]_[GroupTV]_[WEBRip_1080p].mkv"),
        None
    );
    assert_eq!(
        ep("[GroupTV] Lantern_Hollow_2_[01]_[WEBRip_1080p].mkv"),
        e(1, 1)
    );
    assert_eq!(ep("[Group] Lantern Hollow 1004 [E63F2984].mkv"), e(1, 1004));
    assert_eq!(
        ep("[Group] Lantern Hollow - 1004 [E63F2984].mkv"),
        e(1, 1004)
    );
    assert_eq!(ep("Lantern Hollow S3 - 01 (1080p) [5A493522].mkv"), e(3, 1));
    assert_eq!(
        ep("[Group] Lantern Hollow - 12 (S01E12) - (WEB 1080p HEVC) [1ADD8F6D].mkv"),
        e(1, 12)
    );
    // Not episodes: a recap, a creditless opening, a batch's name, a fansub's film.
    assert_eq!(ep("[Group] Lantern Hollow - 10.5 [1080p].mkv"), None);
    assert_eq!(
        ep("[Group] Lantern Hollow - NCOP [BD 1080p FLAC] [BBC3BC68].mkv"),
        None
    );
    assert_eq!(ep("[Group] Lantern Hollow - 01~10 [1080p]"), None);
    assert_eq!(ep("[Group] Lantern Film 2 (2019) [1080p].mkv"), None);
    assert_eq!(ep("[Group] Lantern Film (2019) [1080p].mkv"), None);
    // A season's folder and a name starting with the episode.
    assert_eq!(ep("Lantern Hollow/Season 2/05 - The Bridge.mkv"), e(2, 5));
    assert_eq!(ep("Lantern Hollow/Season 2/05. The Bridge.mkv"), e(2, 5));
    assert_eq!(
        ep("Lantern Hollow/Specials/Lantern Hollow - Pilot Ep 1.mkv"),
        e(0, 1)
    );
    // An album's tracks aren't episodes.
    assert_eq!(ep("Artist - Album (2019)/01 - Song.flac"), None);
    assert_eq!(ep("Film (2019)/Film.2019.1080p.BluRay.x264.mkv"), None);
}

#[test]
fn kinds_samples_and_extras() {
    assert_eq!(kind(Path::new("a.MKV")), Kind::Video);
    assert_eq!(kind(Path::new("a.flac")), Kind::Audio);
    assert_eq!(kind(Path::new("a.en.srt")), Kind::Subtitle);
    assert_eq!(kind(Path::new("a.nfo")), Kind::Text);
    assert_eq!(kind(Path::new("a.r01")), Kind::Archive);
    assert_eq!(kind(Path::new("a.001")), Kind::Archive);
    assert_eq!(kind(Path::new("a.part01.rar")), Kind::Archive);
    assert_eq!(kind(Path::new("a.z02")), Kind::Archive);
    assert_eq!(kind(Path::new("README")), Kind::Other);
    assert!(is_extra(Path::new("Movie/Sample/movie-sample.mkv")));
    assert!(is_extra(Path::new("Movie/movie.sample.mkv")));
    assert!(is_extra(Path::new("Show.S01/show.s01e01.sample.mkv")));
    assert!(is_extra(Path::new("Movie/Featurettes/Making Of.mkv")));
    assert!(is_extra(Path::new("Movie/Movie.Trailer.mp4")));
    assert!(is_extra(Path::new("Movie/Movie.Making.Of.mkv")));
    assert!(is_extra(Path::new("Show/Behind The Scenes/Day 1.mkv")));
    assert!(is_extra(Path::new(
        "[Grp] Show (BD)/NC/[Grp] Show - NCOP1 [1080p].mkv"
    )));
    assert!(is_extra(Path::new("[Grp] Show - NCED2 [1080p].mkv")));
    assert!(is_extra(Path::new("Movie/Screens/screen1.jpg")));
    assert!(!is_extra(Path::new("Movie/Movie.2019.1080p.mkv")));
    assert!(!is_extra(Path::new("Samples of Life (2019).mkv")));
    assert!(!is_extra(Path::new("Show.S01E05.The.Trailer.1080p.mkv")));
    assert!(!is_extra(Path::new("Show/Specials/Show.S00E01.mkv")));
    assert!(is_sample(Path::new("Movie/Sample/x.mkv")));
    assert!(!is_sample(Path::new("Movie/Featurettes/x.mkv")));
}

#[test]
fn a_series_plays_in_episode_order_without_its_extras() {
    let f = files(&[
        ("Show/Season 1/Show.S01E10.mkv", 900),
        ("Show/Season 1/Show.S01E02.mkv", 900),
        ("Show/Season 2/Show.S02E01.mkv", 900),
        ("Show/Season 1/Show.S01E01.mkv", 900),
        ("Show/Sample/sample.mkv", 10),
        ("Show/Show.nfo", 1),
    ]);
    assert_eq!(play_order(&f), vec![3, 1, 0, 2]);
    // Names without episodes: as people sort them.
    let g = files(&[("Part 10.mp4", 1), ("Part 2.mp4", 1), ("Part 1.mp4", 1)]);
    assert_eq!(play_order(&g), vec![2, 1, 0]);
    // An album: its sounds, by track.
    let a = files(&[("02 B.flac", 1), ("01 A.flac", 1), ("cover.jpg", 1)]);
    assert_eq!(play_order(&a), vec![1, 0]);
    // Only a sample: still something to play.
    let s = files(&[("sample.mkv", 1)]);
    assert_eq!(play_order(&s), vec![0]);
    // A complete series: the specials after the seasons.
    let c = files(&[
        ("Show/Specials/Show.S00E01.Christmas.mkv", 1),
        ("Show/Season 2/Show.S02E01.mkv", 1),
        ("Show/Season 1/Show.S01E01.mkv", 1),
    ]);
    assert_eq!(play_order(&c), vec![2, 1, 0]);
}

#[test]
fn each_video_finds_its_subtitles() {
    let f = files(&[
        ("Movie/Movie.2019.1080p.mkv", 900),
        ("Movie/Subs/2_English.srt", 1),
        ("Movie/Subs/3_French.srt", 1),
        ("Movie/Movie.2019.1080p.es.srt", 1),
    ]);
    // One video: every subtitle, English first, then the one beside it, then the folder.
    assert_eq!(subtitles_for(0, &f), vec![1, 3, 2]);
    let s = files(&[
        ("Show/Show.S01E01.mkv", 900),
        ("Show/Show.S01E02.mkv", 900),
        ("Show/Subs/Show.S01E01/2_English.srt", 1),
        ("Show/Subs/Show.S01E02/2_English.srt", 1),
        ("Show/Show.S01E02.fr.srt", 1),
    ]);
    assert_eq!(subtitles_for(0, &s), vec![2]);
    assert_eq!(subtitles_for(1, &s), vec![3, 4]);
    // A subtitles' folder named by the episode alone, the video named otherwise.
    let t = files(&[
        ("Pack/Lantern.Hollow.S01E01.1080p.WEB.mkv", 900),
        ("Pack/Lantern.Hollow.S01E02.1080p.WEB.mkv", 900),
        ("Pack/Subs/S01E02/English.srt", 1),
    ]);
    assert_eq!(subtitles_for(1, &t), vec![2]);
    assert!(subtitles_for(0, &t).is_empty());
    assert_eq!(
        subtitle_language(Path::new("Subs/2_English.srt")),
        Some("en")
    );
    assert_eq!(
        subtitle_language(Path::new("Show.S01E02.fr.srt")),
        Some("fr")
    );
    assert_eq!(
        subtitle_language(Path::new("Movie.en.forced.srt")),
        Some("en")
    );
    assert_eq!(subtitle_language(Path::new("Movie.pt-BR.srt")), Some("pt"));
    assert_eq!(
        subtitle_language(Path::new("Movie.eng.SDH.srt")),
        Some("en")
    );
    assert_eq!(subtitle_language(Path::new("Movie.en.hi.srt")), Some("en"));
    assert_eq!(subtitle_language(Path::new("Movie.hi.srt")), Some("hi"));
    assert_eq!(subtitle_language(Path::new("Movie.srt")), None);
}

/// The key sorts every shape of name as `file_order` does, and a torrent of 40,000 files sorts in
/// a moment (each name read once, not at every comparison).
#[test]
fn the_order_key_agrees_with_file_order_and_is_fast() {
    let mut names: Vec<String> = Vec::new();
    for s in 0..4 {
        for e in (1..12).rev() {
            names.push(format!(
                "Show/Season {s}/Show.S{s:02}E{e:02}.Title.1080p.mkv"
            ));
            names.push(format!(
                "Show/Season {s}/Show.S{s:02}E{e:02}.Title.1080p.en.srt"
            ));
            names.push(format!("Show/Subs/Show.S{s:02}E{e:02}/2_English.srt"));
        }
        names.push(format!("Show/Season {s}/Show.S{s:02}E01E02.mkv"));
    }
    for n in [
        "Show/Sample/sample.mkv",
        "Show/readme 10.txt",
        "Show/readme 9.txt",
        "a.nfo",
    ] {
        names.push(n.to_owned());
    }
    let f: Vec<FileEntry> = names
        .iter()
        .map(|n| FileEntry {
            path: PathBuf::from(n),
            size: 1,
            padding: false,
        })
        .collect();
    let mut by_cmp: Vec<usize> = (0..f.len()).collect();
    by_cmp.sort_by(|a, b| file_order(&f[*a].path, &f[*b].path));
    let mut by_key: Vec<usize> = (0..f.len()).collect();
    by_key.sort_by_cached_key(|i| OrderKey::of(&f[*i].path));
    assert_eq!(by_key, by_cmp);

    let many: Vec<PathBuf> = (0..40_000u32)
        .map(|i| {
            PathBuf::from(format!(
                "Pack/Part {}/Clip.{:05}.S01E{:02}.mkv",
                i % 37,
                i,
                i % 90
            ))
        })
        .collect();
    let t = std::time::Instant::now();
    let mut order: Vec<usize> = (0..many.len()).collect();
    order.sort_by_cached_key(|i| OrderKey::of(&many[*i]));
    let took = t.elapsed();
    assert_eq!(order.len(), 40_000);
    // An unoptimized test build on a busy machine: about 4 s (compared at each step, as
    // `order_key_against_the_comparator` measures: about 22 s).
    assert!(took < std::time::Duration::from_secs(15), "{took:?}");
    eprintln!("40,000 files sorted in {took:?}");
}

/// How long sorting 40,000 names takes with `file_order` compared at each step (each name read
/// again every time) and with `OrderKey` (each read once). A measurement, run by hand:
/// `cargo test -p mdm-torrent --release -- --ignored order_key_against_the_comparator --nocapture`.
#[test]
#[ignore]
fn order_key_against_the_comparator() {
    let many: Vec<PathBuf> = (0..40_000u32)
        .map(|i| {
            PathBuf::from(format!(
                "Pack/Part {}/Clip.{:05}.S01E{:02}.mkv",
                i % 37,
                i,
                i % 90
            ))
        })
        .collect();
    let t = std::time::Instant::now();
    let mut a: Vec<usize> = (0..many.len()).collect();
    a.sort_by(|x, y| file_order(&many[*x], &many[*y]));
    let compared = t.elapsed();
    let t = std::time::Instant::now();
    let mut b: Vec<usize> = (0..many.len()).collect();
    b.sort_by_cached_key(|i| OrderKey::of(&many[*i]));
    let keyed = t.elapsed();
    assert_eq!(a, b);
    eprintln!("40,000 names: compared {compared:?}, keyed {keyed:?}");
}

#[test]
fn natural_order() {
    assert_eq!(natural_cmp("Part 2", "Part 10"), Ordering::Less);
    assert_eq!(natural_cmp("a", "B"), Ordering::Less);
    assert_eq!(natural_cmp("ep01", "ep1"), Ordering::Equal);
}

/// A season pack as releases lay it out, labelled and picked from in one click.
#[test]
fn a_pack_is_labelled_and_picked_from() {
    let f = files(&[
        (
            "Lantern.Hollow.S01-S02/Season 1/Lantern.Hollow.S01E01.mkv",
            900,
        ), // 0
        (
            "Lantern.Hollow.S01-S02/Season 1/Lantern.Hollow.S01E02.mkv",
            900,
        ), // 1
        (
            "Lantern.Hollow.S01-S02/Season 2/Lantern.Hollow.S02E01.mkv",
            900,
        ), // 2
        (
            "Lantern.Hollow.S01-S02/Subs/Lantern.Hollow.S01E01/2_English.srt",
            1,
        ), // 3
        (
            "Lantern.Hollow.S01-S02/Subs/Lantern.Hollow.S02E01/2_English.srt",
            1,
        ), // 4
        ("Lantern.Hollow.S01-S02/Sample/sample.mkv", 10), // 5
        ("Lantern.Hollow.S01-S02/Featurettes/Making Of.mkv", 50), // 6
        ("Lantern.Hollow.S01-S02/Lantern.Hollow.nfo", 1), // 7
        (
            "Lantern.Hollow.S01-S02/Specials/Lantern.Hollow.S00E01.mkv",
            900,
        ), // 8
    ]);
    assert_eq!(label(&f[0].path), Label::Episode(Episode::new(1, 1)));
    assert_eq!(label(&f[3].path), Label::Subtitle(Some("en")));
    assert_eq!(label(&f[5].path), Label::Sample);
    assert_eq!(label(&f[6].path), Label::Extra);
    assert_eq!(label(&f[7].path), Label::Text);
    assert_eq!(label(&f[8].path), Label::Episode(Episode::new(0, 1)));
    let c = contents(&f);
    assert_eq!(c.videos, 4);
    assert_eq!(c.subtitles, 2);
    assert_eq!(c.extras, 2);
    assert_eq!(c.seasons, vec![1, 2, 0]);
    let on = |v: Vec<bool>| -> Vec<usize> { (0..v.len()).filter(|i| v[*i]).collect() };
    let all = vec![true; f.len()];
    assert_eq!(on(pick(&f, &all, Pick::Videos)), vec![0, 1, 2, 8]);
    assert_eq!(
        on(pick(&f, &all, Pick::VideosAndSubtitles)),
        vec![0, 1, 2, 3, 4, 8]
    );
    assert_eq!(
        on(pick(&f, &all, Pick::NoExtras)),
        vec![0, 1, 2, 3, 4, 7, 8]
    );
    assert_eq!(on(pick(&f, &all, Pick::Season(2))), vec![2, 4]);
    assert_eq!(on(pick(&f, &all, Pick::Season(0))), vec![8]);
    let some = pick(&f, &all, Pick::Season(1));
    assert_eq!(on(some.clone()), vec![0, 1, 3]);
    assert_eq!(on(pick(&f, &some, Pick::Invert)), vec![2, 4, 5, 6, 7, 8]);
    assert_eq!(on(pick(&f, &some, Pick::None)), Vec::<usize>::new());
    assert_eq!(on(pick(&f, &some, Pick::All)).len(), f.len());
    // Padding is never chosen.
    let mut padded = f.clone();
    padded[7].padding = true;
    assert!(!pick(&padded, &all, Pick::All)[7]);
    assert!(!pick(&padded, &vec![false; f.len()], Pick::Invert)[7]);
    // Listed: the episodes in order (the special after the seasons), the rest by name, the
    // sample and the extras last.
    let mut order: Vec<usize> = (0..f.len()).collect();
    order.sort_by(|a, b| file_order(&f[*a].path, &f[*b].path));
    assert_eq!(order, vec![0, 3, 1, 2, 4, 8, 7, 6, 5]);
    // The key read once per file orders the same.
    let mut keyed: Vec<usize> = (0..f.len()).rev().collect();
    keyed.sort_by_cached_key(|i| OrderKey::of(&f[*i].path));
    assert_eq!(keyed, order);
    // An album: "videos only" is its sounds.
    let a = files(&[("01 A.flac", 1), ("02 B.flac", 1), ("cover.jpg", 1)]);
    assert_eq!(on(pick(&a, &[true; 3], Pick::Videos)), vec![0, 1]);
}
