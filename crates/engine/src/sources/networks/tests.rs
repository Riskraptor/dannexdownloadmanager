//! The mirror networks' recognisers and list parsers, on samples of each list's format.

use super::*;

fn u(s: &str) -> Url {
    s.parse().unwrap()
}

fn urls(c: &[Candidate]) -> Vec<String> {
    c.iter().map(|c| c.url.to_string()).collect()
}

#[test]
fn sourceforge_links_and_mirror_choices() {
    let p = plan(&[u(
        "https://sourceforge.net/projects/sevenzip/files/7-Zip/24.08/7z2408-x64.exe/download",
    )])
    .unwrap();
    assert_eq!(p.network, "SourceForge");
    assert_eq!(p.rel, "project/sevenzip/7-Zip/24.08/7z2408-x64.exe");
    assert_eq!(
        p.list.as_ref().unwrap().as_str(),
        "https://sourceforge.net/settings/mirror_choices?projectname=sevenzip&filename=7-Zip%2F24.08%2F7z2408-x64.exe"
    );
    // Where it ended: a mirror's address is recognised too.
    let q = plan(&[
        u("https://example.com/whatever"),
        u("https://netix.dl.sourceforge.net/project/sevenzip/7-Zip/24.08/7z2408-x64.exe?viasf=1"),
    ])
    .unwrap();
    assert_eq!(q.rel, p.rel);
    let page = r#"<ul id="mirrorList"><li id="autoselect"> <li id="yer"><li id="netix">
        <li id="altushost-bul"><li id="bad name">"#;
    assert_eq!(
        urls(&candidates(&p, page, "https")),
        vec![
            "https://yer.dl.sourceforge.net/project/sevenzip/7-Zip/24.08/7z2408-x64.exe",
            "https://netix.dl.sourceforge.net/project/sevenzip/7-Zip/24.08/7z2408-x64.exe",
            "https://altushost-bul.dl.sourceforge.net/project/sevenzip/7-Zip/24.08/7z2408-x64.exe",
        ]
    );
}

#[test]
fn apache_closer_json_and_its_sha512() {
    let p = plan(&[u(
        "https://www.apache.org/dyn/closer.lua?path=/httpd/httpd-2.4.62.tar.bz2&action=download",
    )])
    .unwrap();
    assert_eq!(p.rel, "httpd/httpd-2.4.62.tar.bz2");
    assert_eq!(
        p.hash_file.as_ref().unwrap().as_str(),
        "https://downloads.apache.org/httpd/httpd-2.4.62.tar.bz2.sha512"
    );
    let json = r#"{ "backup": [ "https://dlcdn.apache.org/", "https://b.example/apache" ],
        "cca2": "ke", "http": [ "https://dlcdn.apache.org/" ],
        "path_info": "httpd/httpd-2.4.62.tar.bz2", "preferred": "https://dlcdn.apache.org/" }"#;
    assert_eq!(
        urls(&candidates(&p, json, "https")),
        vec![
            "https://dlcdn.apache.org/httpd/httpd-2.4.62.tar.bz2",
            "https://b.example/apache/httpd/httpd-2.4.62.tar.bz2",
        ]
    );
    let old = plan(&[u("https://archive.apache.org/dist/ant/ant-1.0.zip")]).unwrap();
    assert_eq!(
        old.hash_file.unwrap().as_str(),
        "https://archive.apache.org/dist/ant/ant-1.0.zip.sha512"
    );
    assert!(plan(&[u("https://downloads.apache.org/httpd/x.tar.bz2.sha512")]).is_none());
}

#[test]
fn fedora_mirrorlist() {
    let p = plan(&[u(
        "https://download.fedoraproject.org/pub/fedora/linux/releases/41/x/Fedora-41.iso",
    )])
    .unwrap();
    assert_eq!(
        p.list.as_ref().unwrap().as_str(),
        "https://mirrors.fedoraproject.org/mirrorlist?path=pub%2Ffedora%2Flinux%2Freleases%2F41%2Fx%2FFedora-41.iso"
    );
    let list = "# path = pub/fedora/... country = global \n\
                http://mirror.a.example/fedora/linux/releases/41/x/Fedora-41.iso\n\
                https://mirror.b.example/f/releases/41/x/Fedora-41.iso\n";
    assert_eq!(candidates(&p, list, "https").len(), 2);
}

#[test]
fn debian_masterlist_archive_and_cd_images() {
    let list = "Site: cdimage.debian.org\nCountry: SE Sweden\nType: Origin\nCDImage-http: /debian-cd/\n\n\
                Site: deb.debian.org\nType: GeoDNS\nArchive-http: /debian/\n\n\
                Site: ftp.debian.cz\nCountry: CZ Czech Republic\nArchive-http: /debian/\n\n\
                Site: debian.inf.tu-dresden.de\nCountry: DE Germany\nArchive-http: /debian/\nCDImage-http: /debian-cd/\n\n\
                Site: rsync-only.example\nArchive-rsync: debian/\n";
    let cd = plan(&[u(
        "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/debian-12.8.0-amd64-netinst.iso",
    )])
    .unwrap();
    assert_eq!(cd.kind, ListKind::Debian(DebianTree::CdImage));
    assert_eq!(
        cd.hash_file.as_ref().unwrap().as_str(),
        "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/SHA256SUMS"
    );
    let c = candidates(&cd, list, "https");
    assert_eq!(
        urls(&c),
        vec![
            "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/debian-12.8.0-amd64-netinst.iso",
            "https://debian.inf.tu-dresden.de/debian-cd/current/amd64/iso-cd/debian-12.8.0-amd64-netinst.iso",
        ]
    );
    assert_eq!(c[1].country.as_deref(), Some("DE"));
    let pool = plan(&[u(
        "http://deb.debian.org/debian/pool/main/h/hello/hello_2.10-3_amd64.deb",
    )])
    .unwrap();
    let c = candidates(&pool, list, "http");
    assert_eq!(c.len(), 3);
    assert!(c.iter().all(|c| c.url.scheme() == "http"));
    assert_eq!(c[1].url.host_str(), Some("ftp.debian.cz"));
    assert!(plan(&[u("https://ftp.de.debian.org/debian/pool/x.deb")]).is_some());
    assert!(plan(&[u("https://www.debian.org/debian/x.deb")]).is_none());
}

#[test]
fn ubuntu_arch_gnu_kernel() {
    let ub = plan(&[u("http://de.archive.ubuntu.com/ubuntu/pool/main/x/x_1.deb")]).unwrap();
    assert_eq!(
        urls(&candidates(
            &ub,
            "http://archive.ubuntu.com/ubuntu/\nhttps://m.example/ubuntu\n",
            "http"
        )),
        vec![
            "http://archive.ubuntu.com/ubuntu/pool/main/x/x_1.deb",
            "https://m.example/ubuntu/pool/main/x/x_1.deb",
        ]
    );
    let arch = plan(&[u(
        "https://geo.mirror.pkgbuild.com/iso/2026.11.01/archlinux-2026.11.01-x86_64.iso",
    )])
    .unwrap();
    assert_eq!(
        arch.hash_file.as_ref().unwrap().as_str(),
        "https://geo.mirror.pkgbuild.com/iso/2026.11.01/sha256sums.txt"
    );
    let list = "##\n## United States\n#Server = https://ord.mirror.rackspace.com/archlinux/$repo/os/$arch\n\
                Server = http://m.example/arch/$repo/os/$arch\n";
    assert_eq!(
        urls(&candidates(&arch, list, "https")),
        vec![
            "https://ord.mirror.rackspace.com/archlinux/iso/2026.11.01/archlinux-2026.11.01-x86_64.iso",
            "http://m.example/arch/iso/2026.11.01/archlinux-2026.11.01-x86_64.iso",
        ]
    );
    assert!(plan(&[u("https://example.com/archlinux/notes.txt")]).is_none());
    assert!(
        plan(&[u(
            "https://mirror.example/archlinux/extra/os/x86_64/vim-9.pkg.tar.zst"
        )])
        .is_some()
    );

    let gnu = plan(&[u(
        "https://ftpmirror.gnu.org/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz",
    )])
    .unwrap();
    let page = r#"<li><a rel="nofollow" href="https://mirror.csclub.uwaterloo.ca/gnu/">x</a></li>
        <li><a rel="nofollow" href="https://mirror2.evolution-host.com/gnu">y</a></li>
        <li><a href="https://www.fsf.org/donate">no</a></li>"#;
    assert_eq!(
        urls(&candidates(&gnu, page, "https")),
        vec![
            "https://mirror.csclub.uwaterloo.ca/gnu/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz",
            "https://mirror2.evolution-host.com/gnu/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz",
        ]
    );
    let k = plan(&[u(
        "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.12.tar.xz",
    )])
    .unwrap();
    assert_eq!(
        k.hash_file.as_ref().unwrap().as_str(),
        "https://cdn.kernel.org/pub/linux/kernel/v6.x/sha256sums.asc"
    );
    assert_eq!(
        urls(&candidates(&k, "", "https")),
        vec![
            "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.12.tar.xz",
            "https://mirrors.edge.kernel.org/pub/linux/kernel/v6.x/linux-6.12.tar.xz",
        ]
    );
}

#[test]
fn mirrorbits_and_mirrorbrain_redirectors() {
    // VideoLAN: download.videolan.org redirects to get.videolan.org, then to a mirror.
    let hops = [
        u("https://download.videolan.org/pub/videolan/vlc/3.0.21/win64/vlc-3.0.21-win64.exe"),
        u("https://get.videolan.org/vlc/3.0.21/win64/vlc-3.0.21-win64.exe?direct"),
        u("https://mirror.example.ke/videolan/vlc/3.0.21/win64/vlc-3.0.21-win64.exe"),
    ];
    let p = plan(&hops).unwrap();
    assert_eq!(p.network, "mirrorbits");
    assert_eq!(
        p.list.as_ref().unwrap().as_str(),
        "https://get.videolan.org/vlc/3.0.21/win64/vlc-3.0.21-win64.exe?mirrorlist"
    );
    assert_eq!(
        p.hash_file.as_ref().unwrap().as_str(),
        "https://get.videolan.org/vlc/3.0.21/win64/vlc-3.0.21-win64.exe?sha256"
    );
    let page = r#"<a href="https://mirror.example.ke/videolan/vlc/3.0.21/win64/vlc-3.0.21-win64.exe">a</a>
        <a href="http://top-ix.mirror.videolan.org/vlc/3.0.21/win64/vlc-3.0.21-win64.exe">b</a>
        <a href="https://get.videolan.org/vlc/3.0.21/win64/vlc-3.0.21-win64.exe">self</a>
        <a href="https://mirror.example.ke/videolan/vlc/3.0.21/win64/other.exe">other</a>"#;
    assert_eq!(candidates(&p, page, "https").len(), 2);
    let sum =
        "9742689a50e96ddc04d80ceff046b28da2beefd617be18166f8c5e715ec60c59  vlc-3.0.21-win64.exe\n";
    assert_eq!(
        hash_in(sum, "vlc-3.0.21-win64.exe").unwrap().algo,
        Algo::Sha256
    );

    let suse = plan(&[
        u("https://download.opensuse.org/distribution/leap/15.6/iso/x-Media.iso"),
        u("https://download.opensuse.org/distribution/leap/15.6/iso/x-Build710.3-Media.iso"),
        u("https://opensuse.mirror.example/distribution/leap/15.6/iso/x-Build710.3-Media.iso"),
    ])
    .unwrap();
    assert_eq!(
        suse.metalink.unwrap().as_str(),
        "https://download.opensuse.org/distribution/leap/15.6/iso/x-Build710.3-Media.iso.meta4",
        "on the server's own last address"
    );
    assert!(plan(&[u("https://example.com/file.iso")]).is_none());
}

#[test]
fn hash_files_in_every_shape() {
    let sums = "5e9a35b1f7d...  other.iso\n\
                0984b36d0f420487f2766733ff8f9d779ade81d432b08e40e852a675313750bb *the.iso\n";
    assert_eq!(hash_in(sums, "the.iso").unwrap().algo, Algo::Sha256);
    let bsd = "SHA512 (the.iso) = ".to_owned() + &"ab".repeat(64);
    assert_eq!(hash_in(&bsd, "the.iso").unwrap().algo, Algo::Sha512);
    // Apache's gpg --print-md, over two lines.
    let apache = "httpd-2.4.62.tar.bz2: 1234ABCD 1234ABCD 1234ABCD 1234ABCD 1234ABCD 1234ABCD\n\
                  \x20                     1234ABCD 1234ABCD 1234ABCD 1234ABCD 1234ABCD 1234ABCD\n\
                  \x20                     1234ABCD 1234ABCD 1234ABCD 1234ABCD\n";
    assert_eq!(
        hash_in(apache, "httpd-2.4.62.tar.bz2").unwrap().algo,
        Algo::Sha512
    );
    // A clear-signed list (kernel.org's).
    let signed = format!(
        "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\n{}  linux-6.12.tar.xz\n{}  linux-6.12.tar.gz\n-----BEGIN PGP SIGNATURE-----\nxyz\n",
        "aa".repeat(32),
        "bb".repeat(32)
    );
    assert_eq!(
        hash_in(&signed, "linux-6.12.tar.gz").unwrap().value,
        vec![0xbb; 32]
    );
    // Only the hash.
    assert_eq!(hash_in(&"cd".repeat(32), "any").unwrap().algo, Algo::Sha256);
    assert!(hash_in(sums, "missing.iso").is_none());
    assert!(
        hash_in("deadbeef  the.iso", "the.iso").is_none(),
        "CRC32's length"
    );
}
