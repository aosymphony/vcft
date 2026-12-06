//! The numbers of vcft's own messages (specs/msgs/messages.yaml, block
//! 1010-1099) — emitted by number, the catalogue holds the words.

pub const RENAMED: u16 = 1010;
pub const CONTAINERS: u16 = 1011;
pub const NOT_REACHED: u16 = 1012;
pub const NO_CONTAINER: u16 = 1013;
pub const NOT_A_URI: u16 = 1014;
pub const NOT_BUILT_PROVIDER: u16 = 1015;
pub const NO_SCHEME: u16 = 1016;
pub const DONE: u16 = 1017;
pub const FAILED: u16 = 1018;
pub const NEEDED: u16 = 1019;
pub const ENGINES: u16 = 1020;
pub const ADDED: u16 = 1021;
pub const ADDED_NOT_BUILT: u16 = 1022;
pub const REGISTERED: u16 = 1023;
pub const REMOVED: u16 = 1024;
pub const NOT_REGISTERED: u16 = 1025;
pub const REACHED: u16 = 1026;
pub const PROBED: u16 = 1027;
pub const OWNED: u16 = 1028;
pub const REFUSED: u16 = 1029;
pub const CREATED_CONTAINER: u16 = 1030;
pub const DELETED: u16 = 1031;
pub const UPDATED: u16 = 1032;
pub const STATUS: u16 = 1033;
pub const BAD_VALUE: u16 = 1034;
pub const PODS: u16 = 1035;
pub const IMAGES: u16 = 1036;
pub const VOLUMES: u16 = 1037;
pub const NETWORKS: u16 = 1038;
pub const SNAPSHOTS: u16 = 1039;
pub const SNAPSHOT_DONE: u16 = 1040;
pub const NO_SNAPSHOT: u16 = 1041;
pub const EVENTS: u16 = 1042;
pub const EVENT_NOT_WRITTEN: u16 = 1043;
pub const REGISTRY: u16 = 1044;
pub const NO_OBJECT: u16 = 1045;
pub const CREATED: u16 = 1046;
pub const UNREACHED_WARN: u16 = 1047;
pub const BASE_IMAGES: u16 = 1048;
pub const SUMMARY: u16 = 1049;
pub const PULLED: u16 = 1050;
pub const HELD: u16 = 1051;
pub const ROOTLESS_CHECKPOINT: u16 = 1052;
pub const BUILT: u16 = 1053;
pub const COMMITTED: u16 = 1054;
pub const TAGGED: u16 = 1055;
pub const PUSHED: u16 = 1056;
pub const LOADED: u16 = 1057;
pub const SAVED: u16 = 1058;
pub const PRUNED: u16 = 1059;
pub const NOT_A_SOURCE: u16 = 1060;
pub const DIGEST_MISMATCH: u16 = 1061;
pub const NO_INDEX: u16 = 1062;
pub const IMPORTED: u16 = 1063;
pub const PROCESSES: u16 = 1064;
pub const SESSION_OPENED: u16 = 1070;
pub const SESSION_CLOSED: u16 = 1071;
pub const PLATFORMS: u16 = 1072;
pub const PLATFORM_ADDED: u16 = 1073;
pub const PLATFORM_REPLACED: u16 = 1074;
pub const PLATFORM_REMOVED: u16 = 1075;
pub const PLATFORM_REACHED: u16 = 1076;
pub const NOT_OFFERED: u16 = 1077;
pub const ELSEWHERE: u16 = 1078;
pub const NODE_NOT_REACHED: u16 = 1079;
pub const OTHER_ACCOUNT: u16 = 1080;
pub const CLASS_REFUSED: u16 = 1082;
pub const CLASS_FINDING: u16 = 1083;
pub const PLATFORMS_IMPORTED: u16 = 1084;
pub const CLASSES_CHECKED: u16 = 1085;
pub const KUBE_REACHED: u16 = 1090;
pub const KUBE_RIGHT_MISSING: u16 = 1091;
pub const KUBE_WORKLOADS: u16 = 1092;
pub const DEPRECATED: u16 = 1093;
pub const OLD_REGISTRY: u16 = 1094;
pub const IMAGE_RULE: u16 = 1095;
pub const IMAGE_WARNING: u16 = 1096;
pub const IMAGE_SIGNED: u16 = 1097;
pub const IMAGE_NOT_CHECKED: u16 = 1098;
pub const SCANNED: u16 = 1099;
pub const NOT_SCANNED: u16 = 1100;
pub const DATABASE_OLD: u16 = 1101;
pub const BACKED_UP: u16 = 1102;
pub const RESTORED: u16 = 1103;
pub const RESTORE_TESTED: u16 = 1104;
/// container failover: what the node's watch does (op/vcft docs/md/failover.md)
pub const FAILOVER_WATCH: u16 = 1105;
pub const FAILOVER_WARN: u16 = 1106;

/// Every number above (the test holds the catalogue to it).
#[cfg(test)]
pub const ALL: &[u16] = &[
    RENAMED, CONTAINERS, NOT_REACHED, NO_CONTAINER, NOT_A_URI, NOT_BUILT_PROVIDER, NO_SCHEME, DONE, FAILED, NEEDED, ENGINES, ADDED, ADDED_NOT_BUILT, REGISTERED, REMOVED, NOT_REGISTERED, REACHED, PROBED,
    OWNED, REFUSED, CREATED_CONTAINER, DELETED, UPDATED, STATUS, BAD_VALUE, PODS, IMAGES, VOLUMES, NETWORKS, SNAPSHOTS, SNAPSHOT_DONE, NO_SNAPSHOT, EVENTS, EVENT_NOT_WRITTEN, REGISTRY, NO_OBJECT,
    CREATED, UNREACHED_WARN, BASE_IMAGES, SUMMARY, PULLED, HELD, ROOTLESS_CHECKPOINT, BUILT, COMMITTED, TAGGED, PUSHED, LOADED, SAVED, PRUNED, NOT_A_SOURCE, DIGEST_MISMATCH, NO_INDEX, IMPORTED,
    PROCESSES, SESSION_OPENED, SESSION_CLOSED, PLATFORMS, PLATFORM_ADDED, PLATFORM_REPLACED, PLATFORM_REMOVED, PLATFORM_REACHED, NOT_OFFERED, ELSEWHERE, NODE_NOT_REACHED, OTHER_ACCOUNT, CLASS_REFUSED, CLASS_FINDING, PLATFORMS_IMPORTED, CLASSES_CHECKED, KUBE_REACHED, KUBE_RIGHT_MISSING, KUBE_WORKLOADS, DEPRECATED, OLD_REGISTRY, IMAGE_RULE, IMAGE_WARNING, IMAGE_SIGNED, IMAGE_NOT_CHECKED, SCANNED, NOT_SCANNED, DATABASE_OLD, BACKED_UP, RESTORED, RESTORE_TESTED, FAILOVER_WATCH, FAILOVER_WARN,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_is_catalogued_and_every_catalogued_one_is_used() {
        let cat = msgh_lib::Catalog::from_yaml(vcft_lib_core::surface::FAMILY.catalog).expect("the catalogue parses");
        for n in ALL {
            assert!(cat.messages.contains_key(n), "{n} is not catalogued");
        }
        for n in cat.messages.keys().filter(|n| (1010..1100).contains(*n)) {
            assert!(ALL.contains(n), "{n} is catalogued but no constant names it");
        }
    }
}
