//! Immutable pins for official Eclipse Temurin Windows x64 JRE ZIPs.
//! No paths, download URLs or digests are supplied from the front end.
use super::Check;
use std::path::{Path, PathBuf};

pub(super) struct Pin {
    pub major: u16,
    pub repository: u32,
    pub release: &'static str,
    pub build: &'static str,
    pub archive: &'static str,
    pub tag: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub tree_bytes: u64,
    pub tree: &'static str,
}
impl Pin {
    pub fn target(&self, tools: &Path) -> PathBuf {
        if self.major == 25 {
            tools.join("redtick-jre")
        } else {
            tools.join(format!("redtick-jre-{}", self.major))
        }
    }
    pub fn url(&self) -> String {
        format!(
            "https://github.com/adoptium/temurin{}-binaries/releases/download/{}/{}",
            self.major, self.tag, self.archive
        )
    }
}

pub(super) const PINS: [Pin; 4] = [
    Pin {
        major: 8,
        repository: 372924428,
        release: "1.8.0_514",
        build: "8u514-b01",
        archive: "OpenJDK8U-jre_x64_windows_hotspot_8u514b01.zip",
        tag: "jdk8u514-b01",
        size: 40_149_424,
        sha256: "24c1162da5716dc261a57544a9a97ab302f5b3bd425ebea68769a39a29af3efe",
        tree_bytes: 101_449_812,
        tree: "5cbfd6abaddd5a394a15b73ae3dfe458ee1e2248fca852cace9fecb956e6c48f",
    },
    Pin {
        major: 17,
        repository: 372925194,
        release: "17.0.21.1",
        build: "17.0.21.1+2",
        archive: "OpenJDK17U-jre_x64_windows_hotspot_17.0.21.1_2.zip",
        tag: "jdk-17.0.21.1%2B2",
        size: 43_874_958,
        sha256: "739d8f2fd286dc2736d55cc8c9260980baefd275ad48cda242335bb0f08e0795",
        tree_bytes: 131_140_890,
        tree: "0ee9ed493733421b95ae0ea7add685ae17c4f7f96293aee17321117205b69ae2",
    },
    Pin {
        major: 21,
        repository: 602574963,
        release: "21.0.13.1",
        build: "21.0.13.1+2",
        archive: "OpenJDK21U-jre_x64_windows_hotspot_21.0.13.1_2.zip",
        tag: "jdk-21.0.13.1%2B2",
        size: 49_108_427,
        sha256: "e15ee1e54a5a3b38027a09cedfa87bc3348d7dd3ce50866dd3d9671d7fffc6c1",
        tree_bytes: 151_851_243,
        tree: "00049ff1e6df5f5279ba89048ad4c9a089c28bb480206db8a34ef96d113824d3",
    },
    Pin {
        major: 25,
        repository: 901810329,
        release: "25.0.5.1",
        build: "25.0.5.1+2",
        archive: "OpenJDK25U-jre_x64_windows_hotspot_25.0.5.1_2.zip",
        tag: "jdk-25.0.5.1%2B2",
        size: 58_599_439,
        sha256: "3260a1b9899f30ac80d737daafc053042c525249f52d066101fbf81d78d73f25",
        tree_bytes: 188_142_724,
        tree: "f799c0c0ae28ad6127f3e147ee13b19ab67f6ef237bea86fc2a8961c3706dd62",
    },
];
pub(super) fn pin(major: u16) -> Check<&'static Pin> {
    PINS.iter()
        .find(|p| p.major == major)
        .ok_or("此版本需要尚未支持的 Java。当前可用 Java 8、17、21 和 25。")
}
