pub const APPID: u32 = 3116;
pub const CLIENTVER: u32 = 11440;

pub const SALT_MD5: &str = "LnT6xpN3khm36zse0QzvmgTZ3waWdRSA";
pub const SALT_SIGNKEY: &str = "185672dd44712f60bb1736df5a377e82";
pub const SALT_WEB: &str = "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt";
pub const SALT_REGISTER: &str = "1014";

pub const RSA_PUBLIC: &str = include_str!("../keys/lite_public.pem");
pub const FP_RSA_PUBLIC: &str = include_str!("../keys/lite_fingerprint.pem");

pub const PAGE_ID: u64 = 967_177_915;
pub const P_PAGE_ID: &str = "356753938,823673182,967485191";
pub const PID: u32 = 411;
pub const SEARCH_CLIENTVER: u32 = 201;

pub const UA_DEFAULT: &str = "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi";
pub const UA_LOGIN: &str = "Android16-1070-11440-130-0-LOGIN-wifi";

pub const KG_RC: &str = "1";
pub const KG_THASH: &str = "5d816a0";
pub const KG_REC: &str = "1";
pub const KG_RF: &str = "B9EDA08A64250DEFFBCADDEE00F8F25F";
pub const GITVERSION: &str = "5f0b7c4";

pub const T1_KEY: &str = "5e4ef500e9597fe004bd09a46d8add98";
pub const T1_IV: &str = "04bd09a46d8add98";
pub const T2_KEY: &str = "fd14b35e3f81af3817a20ae7adae7020";
pub const T2_IV: &str = "17a20ae7adae7020";
pub const T2_MIDDLE: &str = "0f607264fc6318a92b9e13c65db7cd3c";

pub const FP_IV: &[u8; 16] = b"kugousecurity123";
pub const KRC_KEY: [u8; 16] = [64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105];

pub const CHARSET_UPPER: &[u8; 36] = b"1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ";
