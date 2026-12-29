pub const ATTRIBUTE_MASS_ID: i32 = 4;
pub const ATTRIBUTE_CAPACITOR_NEED_ID: i32 = 6;
pub const ATTRIBUTE_POWER_OUTPUT_ID: i32 = 11;
pub const ATTRIBUTE_POWER_LOAD_ID: i32 = 15;
pub const ATTRIBUTE_POWER_ID: i32 = 30;
pub const ATTRIBUTE_CAPACITY_ID: i32 = 38;
pub const ATTRIBUTE_CPU_OUTPUT_ID: i32 = 48;
pub const ATTRIBUTE_CPU_LOAD_ID: i32 = 49;
pub const ATTRIBUTE_CPU_ID: i32 = 50;
pub const ATTRIBUTE_VOLUME_ID: i32 = 161;
pub const ATTRIBUTE_RADIUS_ID: i32 = 162;
pub const ATTRIBUTE_SKILL_LEVEL_ID: i32 = 280;
pub const ATTRIBUTE_UPGRADE_LOAD_ID: i32 = 1152;
pub const ATTRIBUTE_REMOTE_RESISTANCE_ID: i32 = 2138;
pub const ATTRIBUTE_PILOT_SECURITY_STATUS_ID: i32 = 2610;
/** warfareBuff1 to warfareBuff4, as their (id, value) attribute pair. */
pub const ATTRIBUTE_WARFARE_BUFFS: [(i32, i32); 4] =
    [(2468, 2469), (2470, 2471), (2472, 2473), (2536, 2537)];
/** AttributeIDs for requiredSkill1, requiredSkill2, .. */
pub const ATTRIBUTE_SKILLS: [i32; 6] = [182, 183, 184, 1285, 1289, 1290];
/** AttributeIDs for requiredSkill1Level, requiredSkill2Level, .. */
pub const ATTRIBUTE_SKILL_LEVELS: [i32; 6] = [277, 278, 279, 1286, 1287, 1288];
/** Power and CPU attributes rounded to 2 decimal places after calculation. */
pub const ATTRIBUTE_ROUND_TWO_DECIMALS: [i32; 6] = [
    ATTRIBUTE_POWER_OUTPUT_ID,
    ATTRIBUTE_POWER_LOAD_ID,
    ATTRIBUTE_POWER_ID,
    ATTRIBUTE_CPU_OUTPUT_ID,
    ATTRIBUTE_CPU_LOAD_ID,
    ATTRIBUTE_CPU_ID,
];
