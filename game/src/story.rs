//! Story data for "Bamboo Fist: Legend of the Misty Valley" — an original tale. Missions, dialogue and
//! cutscene scripts live here so writers can edit them without touching systems code.

use bevy::math::{vec2, vec3, Vec2, Vec3};

pub struct Line {
    pub who: &'static str,
    pub text: &'static str,
}

const fn l(who: &'static str, text: &'static str) -> Line {
    Line { who, text }
}

pub struct Dialogue {
    pub id: &'static str,
    pub lines: &'static [Line],
}

pub const DIALOGUES: &[Dialogue] = &[
    Dialogue {
        id: "lin_intro",
        lines: &[
            l("Master Lin", "Bao. You are late again. The mist has already climbed halfway up the stairs."),
            l("Bao", "Sorry, Master Lin! I was... practising breakfast."),
            l("Master Lin", "Then let us see what breakfast has taught you. Strike the training posts: light and quick, like rain on bamboo."),
        ],
    },
    Dialogue {
        id: "lin_heavy",
        lines: &[
            l("Master Lin", "Better. Now root your feet. The Mountain Palm does not ask permission. It simply arrives."),
            l("Master Lin", "Strike the iron-wood post with a heavy blow."),
        ],
    },
    Dialogue {
        id: "lin_after",
        lines: &[
            l("Master Lin", "Your belly is strong. Your feet are lazy. Remember this: block the moment before a blow lands, and its strength becomes yours."),
            l("Master Lin", "And when a blow cannot be blocked, do not argue with it. Move. A leaf in the wind is never struck by the wind."),
            l("Bao", "Block early, roll away, don't argue with the wind. Got it!"),
            l("Master Lin", "...Do you smell smoke?"),
        ],
    },
    Dialogue {
        id: "lin_go",
        lines: &[
            l("Master Lin", "Smoke over Willowbrook. Bandits, unless I am very much mistaken, and I rarely am."),
            l("Master Lin", "Go, Bao! Take the Cloudstep Stairs. I will follow at an old pangolin's pace."),
        ],
    },
    Dialogue {
        id: "raid",
        lines: &[
            l("Wolf Bandit", "Hand over the rice sacks and nobody gets bitten!"),
            l("Bao", "Hey! Nobody bites anybody in Willowbrook. Except me. Mostly dumplings."),
            l("Wolf Bandit", "A panda? Ha! Get him, boys!"),
        ],
    },
    Dialogue {
        id: "wen_after",
        lines: &[
            l("Elder Wen", "Bao! Bless your round belly. Those were Iron Tusk's wolves."),
            l("Elder Wen", "They stole the Lotus Bell from our shrine last night. Without its morning chime, the mist will swallow the whole valley."),
            l("Bao", "Then I'll get it back. Today. Right now. After a snack."),
            l("Elder Wen", "Not alone, and not as you are. The old masters hid three scrolls of the Bamboo Fist: Wind, Thunder and Mountain."),
            l("Elder Wen", "Seek the Whispering Bamboo to the west, the Stone Forest to the south-west, and the Old Watchtower beyond Howling Ridge."),
        ],
    },
    Dialogue { id: "scroll_wind", lines: &[l("Bao", "The Scroll of Wind! 'Spin like the gale, and let the gale carry your feet.' Ooh, spinning!")] },
    Dialogue { id: "scroll_thunder", lines: &[l("Bao", "The Scroll of Thunder! 'Gather the storm in your palm... then let it go.' My paws are tingling!")] },
    Dialogue { id: "scroll_mountain", lines: &[l("Bao", "The Scroll of the Mountain. 'A mountain does not hurry, yet it is never moved.' I can do not-hurrying.")] },
    Dialogue { id: "scrolls_done", lines: &[l("Bao", "Three scrolls! I can feel it: my belly is humming. Back to Willowbrook!")] },
    Dialogue {
        id: "ambush",
        lines: &[
            l("Wolf Captain", "There he is, the panda who thinks he's a hero! Nobody leaves this bridge!"),
            l("Bao", "Good, because I wasn't leaving. I just got here."),
        ],
    },
    Dialogue {
        id: "wen_camp",
        lines: &[
            l("Elder Wen", "You held the bridge! One of the wolves dropped this map. Their camp is on Howling Ridge, east past the terraces."),
            l("Elder Wen", "If the bell is anywhere, it will be there. Go carefully. Boars guard that camp."),
        ],
    },
    Dialogue {
        id: "camp_note",
        lines: &[
            l("Bao", "No bell. Just a note: 'Bring the Lotus Bell to Tuskgate. The valley will kneel when the mist rises. - I.T.'"),
            l("Bao", "Tuskgate Fortress, south-east beyond the lake. Okay, Iron Tusk. Ready or not."),
        ],
    },
    Dialogue {
        id: "boss_intro",
        lines: &[
            l("Iron Tusk", "So you're the dumpling who has been knocking over my wolves."),
            l("Bao", "Bao. Just Bao. And I'm here for the bell."),
            l("Iron Tusk", "The bell stays silent. When the mist takes this valley, every village will pay Iron Tusk to keep its lanterns lit."),
            l("Bao", "Or you could just give it back, and we skip the part where you fall down a lot."),
            l("Iron Tusk", "HA! Come here, little cub!"),
        ],
    },
    Dialogue { id: "boss_phase2", lines: &[l("Iron Tusk", "Wolves! To me!")] },
    Dialogue {
        id: "boss_end",
        lines: &[l("Iron Tusk", "Beaten... by a panda... in a vest..."), l("Bao", "It's a very good vest."), l("Bao", "The Lotus Bell! Time to take you home.")],
    },
    Dialogue {
        id: "ending",
        lines: &[
            l("Master Lin", "You brought it home."),
            l("Bao", "With a few new moves. And only a few bruises."),
            l("Master Lin", "Then ring it, Bao. Let the valley wake."),
        ],
    },
    Dialogue {
        id: "ending2",
        lines: &[
            l("Master Lin", "The Bamboo Fist bends, but it never breaks. Neither did you."),
            l("Bao", "Does this mean I'm not late anymore?"),
            l("Master Lin", "It means breakfast is on me."),
        ],
    },
    // side characters
    Dialogue {
        id: "hu",
        lines: &[l("Auntie Hu", "Tea's hot and the buns are steaming. Going after bandits? Grab dumplings when you see them. They mend what tea can't.")],
    },
    Dialogue {
        id: "pip",
        lines: &[
            l("Pip", "Did you know twenty-four Jade Lotuses are hidden around the valley? I found one in the well once!"),
            l("Pip", "...Okay, it was a frog. But it was a green frog."),
        ],
    },
    Dialogue {
        id: "tao",
        lines: &[l("Ferryman Tao", "Calm water today. The old masters meditated on Lotus Isle. The shrine there still hums if you sit beside it.")],
    },
    Dialogue {
        id: "mei",
        lines: &[l("Farmer Mei", "Wolves trampled half my rice terraces. If you see any on the eastern road, give them a bump from me.")],
    },
    Dialogue { id: "lin_idle", lines: &[l("Master Lin", "Patience, Bao. Even the river reaches the lake one stone at a time.")] },
    Dialogue { id: "wen_idle", lines: &[l("Elder Wen", "The valley breathes easier with you around, Bao.")] },
    Dialogue { id: "lin_free", lines: &[l("Master Lin", "The valley is wide. Go and see it: lotuses, shrines, the odd wolf who has not learned his lesson.")] },
];

pub fn dialogue(id: &str) -> Option<&'static Dialogue> {
    DIALOGUES.iter().find(|d| d.id == id)
}

pub const BARKS: &[&str] = &[
    "Morning, Bao!",
    "Mind the mist today.",
    "Is it true you can break a plank with your belly?",
    "Fresh peaches at the market!",
    "Stay away from Howling Ridge, dear.",
    "The bell didn't ring this morning...",
    "My grandmother trained at Cloudstep, you know.",
    "Those wolves took my best wok!",
];

// ----------------------------------------------------------------------------------------- missions
#[derive(Clone, Copy, Debug)]
pub enum Obj {
    TalkTo(&'static str),
    GoTo(Vec2, f32),
    Dummies(u32),
    HeavyDummy,
    Defeat(&'static str),
    Scrolls,
    Ambush,
    Interact(&'static str),
    Cutscene(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub enum Trig {
    Spawn(&'static str),
    Dialogue(&'static str),
    Cutscene(&'static str),
    Checkpoint(Vec2, f32),
    Hint(&'static str),
    Music(&'static str),
}

pub struct ObjectiveDef {
    pub text: &'static str,
    pub obj: Obj,
    pub marker: Option<Vec2>,
    pub on_start: &'static [Trig],
    pub on_done: &'static [Trig],
}

pub struct MissionDef {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub objectives: &'static [ObjectiveDef],
}

const fn o(text: &'static str, obj: Obj, marker: Option<Vec2>, on_start: &'static [Trig], on_done: &'static [Trig]) -> ObjectiveDef {
    ObjectiveDef { text, obj, marker, on_start, on_done }
}

pub const NPC_LIN_POS: Vec2 = vec2(36.0, -330.0);
pub const NPC_WEN_POS: Vec2 = vec2(28.0, 50.0);
pub const DUMMY_POS: [Vec2; 4] = [vec2(22.0, -338.0), vec2(28.0, -342.0), vec2(36.0, -342.0), vec2(42.0, -338.0)];
pub const HEAVY_DUMMY_POS: Vec2 = vec2(32.0, -348.0);
pub const BELL_TOWER_POS: Vec2 = vec2(66.0, -352.0);
pub const CAMP_CHEST_POS: Vec2 = vec2(336.0, -46.0);
pub const BOSS_BELL_POS: Vec2 = vec2(322.0, 352.0);

pub const MISSIONS: &[MissionDef] = &[
    MissionDef {
        id: "m1",
        title: "Morning Lessons",
        summary: "Master Lin is waiting in the training yard of Cloudstep Monastery.",
        objectives: &[
            o("Talk to Master Lin", Obj::TalkTo("lin"), Some(NPC_LIN_POS), &[Trig::Hint("WASD / Left Stick to move  -  Mouse / Right Stick to look  -  E / D-Pad Up to talk")], &[Trig::Dialogue("lin_intro")]),
            o("Strike the training posts", Obj::Dummies(4), Some(vec2(32.0, -340.0)), &[Trig::Hint("Left Mouse / X: Light attack. Press repeatedly for a four-hit combo.")], &[Trig::Dialogue("lin_heavy")]),
            o("Break the iron-wood post with a heavy strike", Obj::HeavyDummy, Some(HEAVY_DUMMY_POS), &[Trig::Hint("Right Mouse / Y: Heavy attack (Mountain Palm). Also finishes combos.")], &[]),
            o("Return to Master Lin", Obj::TalkTo("lin"), Some(NPC_LIN_POS), &[], &[Trig::Dialogue("lin_after"), Trig::Dialogue("lin_go")]),
            o("Descend the Cloudstep Stairs to Willowbrook", Obj::GoTo(vec2(22.0, 20.0), 22.0), Some(vec2(22.0, 10.0)), &[Trig::Hint("Shift / L3: Sprint  -  Space / A: Jump  -  M: World map"), Trig::Music("explore")], &[]),
        ],
    },
    MissionDef {
        id: "m2",
        title: "Smoke over Willowbrook",
        summary: "Wolf bandits are raiding the village square.",
        objectives: &[
            o("Drive the bandits out of the square", Obj::Defeat("village_raid"), Some(vec2(22.0, 62.0)), &[Trig::Spawn("village_raid"), Trig::Cutscene("raid"), Trig::Hint("F / RB: Block. Tap just before a hit to PARRY.  Ctrl / B: Dodge roll.  Tab / LB: Lock on.")], &[Trig::Checkpoint(vec2(22.0, 58.0), 0.0)]),
            o("Talk to Elder Wen", Obj::TalkTo("wen"), Some(NPC_WEN_POS), &[Trig::Music("village")], &[Trig::Dialogue("wen_after")]),
        ],
    },
    MissionDef {
        id: "m3",
        title: "Scrolls of the Bamboo Fist",
        summary: "Three scrolls of the old masters lie hidden in the valley: Wind, Thunder and Mountain.",
        objectives: &[o(
            "Recover the three scrolls",
            Obj::Scrolls,
            None,
            &[Trig::Spawn("bamboo_guard"), Trig::Spawn("stone_guard"), Trig::Spawn("tower_guard"), Trig::Hint("Explore! Scrolls are marked on your compass and map (M).")],
            &[Trig::Dialogue("scrolls_done")],
        )],
    },
    MissionDef {
        id: "m4",
        title: "Ambush at the Stone Bridge",
        summary: "Return to Willowbrook. Something waits at the river.",
        objectives: &[
            o("Return to Willowbrook by the Stone Bridge", Obj::GoTo(vec2(-79.0, 60.0), 14.0), Some(vec2(-79.0, 60.0)), &[], &[Trig::Dialogue("ambush")]),
            o("Survive the ambush", Obj::Ambush, Some(vec2(-79.0, 60.0)), &[Trig::Music("combat")], &[Trig::Checkpoint(vec2(-50.0, 60.0), 1.57)]),
            o("Report to Elder Wen", Obj::TalkTo("wen"), Some(NPC_WEN_POS), &[], &[Trig::Dialogue("wen_camp")]),
        ],
    },
    MissionDef {
        id: "m5",
        title: "Howling Ridge",
        summary: "Raid the bandit camp east of the terrace farms.",
        objectives: &[
            o("Reach Howling Ridge", Obj::GoTo(vec2(318.0, -36.0), 40.0), Some(vec2(330.0, -40.0)), &[], &[]),
            o("Defeat the bandits at the camp", Obj::Defeat("camp"), Some(vec2(330.0, -40.0)), &[Trig::Spawn("camp")], &[Trig::Checkpoint(vec2(320.0, -40.0), 0.0)]),
            o("Search the camp's loot chest", Obj::Interact("camp_chest"), Some(CAMP_CHEST_POS), &[], &[Trig::Dialogue("camp_note")]),
        ],
    },
    MissionDef {
        id: "m6",
        title: "Tuskgate",
        summary: "Storm Iron Tusk's fortress and take back the Lotus Bell.",
        objectives: &[
            o("Break through the fortress gate", Obj::Defeat("fort_gate"), Some(vec2(280.0, 328.0)), &[Trig::Spawn("fort_gate")], &[Trig::Checkpoint(vec2(286.0, 330.0), 1.57)]),
            o("Confront Iron Tusk", Obj::GoTo(vec2(318.0, 334.0), 18.0), Some(vec2(322.0, 336.0)), &[], &[Trig::Spawn("boss"), Trig::Cutscene("boss_intro")]),
            o("Defeat Iron Tusk", Obj::Defeat("boss"), Some(vec2(322.0, 336.0)), &[Trig::Music("boss")], &[Trig::Dialogue("boss_end")]),
            o("Take the Lotus Bell", Obj::Interact("boss_bell"), Some(BOSS_BELL_POS), &[Trig::Music("victory")], &[]),
        ],
    },
    MissionDef {
        id: "m7",
        title: "The Bell of Dawn",
        summary: "Carry the Lotus Bell up to Cloudstep Monastery.",
        objectives: &[
            o("Bring the Lotus Bell to the monastery bell tower", Obj::GoTo(BELL_TOWER_POS, 9.0), Some(BELL_TOWER_POS), &[Trig::Hint("Tip: open the map (M) and fast-travel between shrines you have visited.")], &[Trig::Dialogue("ending")]),
            o("Ring the Lotus Bell", Obj::Interact("ring_bell"), Some(BELL_TOWER_POS), &[], &[Trig::Cutscene("ending"), Trig::Dialogue("ending2")]),
        ],
    },
];

// ----------------------------------------------------------------------------------------- cutscenes
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub dur: f32,
    pub eye0: Vec3,
    pub eye1: Vec3,
    pub look0: Vec3,
    pub look1: Vec3,
    pub fov: f32,
    pub text: Option<(&'static str, &'static str)>,
    /// Large centred title card.
    pub title: Option<&'static str>,
}

const fn shot(dur: f32, eye0: Vec3, eye1: Vec3, look0: Vec3, look1: Vec3, text: Option<(&'static str, &'static str)>) -> Shot {
    Shot { dur, eye0, eye1, look0, look1, fov: 0.85, text, title: None }
}

pub struct Cutscene {
    pub id: &'static str,
    pub shots: &'static [Shot],
    pub time_of_day: Option<f32>,
}

pub const CUTSCENES: &[Cutscene] = &[
    Cutscene {
        id: "intro",
        time_of_day: Some(0.27),
        shots: &[
            shot(
                8.0,
                vec3(120.0, 140.0, 560.0),
                vec3(60.0, 90.0, 300.0),
                vec3(20.0, 30.0, -100.0),
                vec3(30.0, 50.0, -300.0),
                Some(("", "Long ago, the masters of the Misty Valley learned to move like bamboo: rooted, patient, and impossible to break.")),
            ),
            shot(
                7.0,
                vec3(-50.0, 28.0, 130.0),
                vec3(70.0, 24.0, 118.0),
                vec3(18.0, 10.0, 60.0),
                vec3(22.0, 10.0, 55.0),
                Some(("", "Each dawn the Lotus Bell rang out over Willowbrook, and the mist drew back from the fields.")),
            ),
            shot(
                7.0,
                vec3(110.0, 105.0, -250.0),
                vec3(80.0, 98.0, -318.0),
                vec3(30.0, 82.0, -360.0),
                vec3(30.0, 82.0, -362.0),
                Some(("", "But this morning, the bell was silent. And high above, at Cloudstep Monastery, one very round student was about to be very late.")),
            ),
            Shot {
                dur: 5.0,
                eye0: vec3(32.0, 80.6, -318.0),
                eye1: vec3(34.0, 80.2, -321.0),
                look0: vec3(36.0, 79.4, -328.0),
                look1: vec3(36.0, 79.4, -330.0),
                fov: 0.7,
                text: None,
                title: Some("BAMBOO FIST\nLegend of the Misty Valley"),
            },
        ],
    },
    Cutscene {
        id: "raid",
        time_of_day: None,
        shots: &[
            shot(4.0, vec3(40.0, 16.0, 90.0), vec3(34.0, 13.0, 80.0), vec3(22.0, 9.5, 62.0), vec3(22.0, 9.5, 62.0), Some(("Wolf Bandit", "Hand over the rice sacks and nobody gets bitten!"))),
            shot(3.5, vec3(10.0, 12.0, 40.0), vec3(14.0, 11.0, 44.0), vec3(22.0, 10.0, 60.0), vec3(22.0, 10.0, 62.0), Some(("Bao", "Hey! Nobody bites anybody in Willowbrook. Except me. Mostly dumplings."))),
            shot(2.5, vec3(28.0, 11.5, 70.0), vec3(26.0, 11.0, 68.0), vec3(22.0, 10.0, 62.0), vec3(22.0, 10.0, 62.0), Some(("Wolf Bandit", "A panda? Ha! Get him, boys!"))),
        ],
    },
    Cutscene {
        id: "boss_intro",
        time_of_day: None,
        shots: &[
            shot(4.5, vec3(300.0, 20.0, 320.0), vec3(306.0, 18.0, 326.0), vec3(322.0, 16.0, 336.0), vec3(322.0, 16.5, 336.0), Some(("Iron Tusk", "So you're the dumpling who has been knocking over my wolves."))),
            shot(3.5, vec3(318.0, 17.0, 322.0), vec3(317.0, 16.6, 324.0), vec3(312.0, 15.4, 330.0), vec3(312.0, 15.4, 330.0), Some(("Bao", "Bao. Just Bao. And I'm here for the bell."))),
            shot(
                6.0,
                vec3(326.0, 15.0, 328.0),
                vec3(328.0, 15.5, 330.0),
                vec3(322.0, 16.6, 336.0),
                vec3(322.0, 16.8, 336.0),
                Some(("Iron Tusk", "The bell stays silent. When the mist takes this valley, every village will pay Iron Tusk to keep its lanterns lit.")),
            ),
            shot(4.0, vec3(306.0, 16.0, 336.0), vec3(308.0, 16.0, 334.0), vec3(314.0, 15.3, 332.0), vec3(314.0, 15.3, 332.0), Some(("Bao", "Or you could give it back, and we skip the part where you fall down a lot."))),
            shot(2.5, vec3(316.0, 15.0, 332.0), vec3(318.0, 15.0, 333.0), vec3(322.0, 17.0, 336.0), vec3(322.0, 17.5, 336.0), Some(("Iron Tusk", "HA! Come here, little cub!"))),
        ],
    },
    Cutscene {
        id: "ending",
        time_of_day: Some(0.26),
        shots: &[
            shot(5.0, vec3(80.0, 86.0, -340.0), vec3(76.0, 84.0, -346.0), vec3(66.0, 82.0, -352.0), vec3(66.0, 83.0, -352.0), Some(("", "DONG..."))),
            shot(8.0, vec3(60.0, 95.0, -300.0), vec3(40.0, 70.0, -100.0), vec3(20.0, 20.0, 40.0), vec3(20.0, 10.0, 80.0), Some(("", "The chime rolled down the Cloudstep Stairs, across the rice terraces, over Mirror Lake...")),),
            shot(7.0, vec3(-40.0, 24.0, 110.0), vec3(60.0, 22.0, 105.0), vec3(20.0, 9.0, 60.0), vec3(22.0, 9.0, 58.0), Some(("", "...and the mist drew back from Willowbrook, as it always had, and as it always would."))),
        ],
    },
];

pub fn cutscene(id: &str) -> Option<&'static Cutscene> {
    CUTSCENES.iter().find(|c| c.id == id)
}

/// Named NPCs: (id, display name, model, position, facing yaw, dialogue when idle).
pub const NPCS: &[(&str, &str, &str, Vec2, f32, &str)] = &[
    ("lin", "Master Lin", "master_lin", NPC_LIN_POS, 3.14, "lin_idle"),
    ("wen", "Elder Wen", "villager_sheep", NPC_WEN_POS, 0.6, "wen_idle"),
    ("hu", "Auntie Hu", "villager_pig", vec2(4.0, 70.0), 1.2, "hu"),
    ("pip", "Pip", "villager_rabbit", vec2(32.0, 76.0), -2.4, "pip"),
    ("tao", "Ferryman Tao", "villager_rabbit", vec2(52.0, 252.0), 0.4, "tao"),
    ("mei", "Farmer Mei", "villager_sheep", vec2(150.0, 72.0), -1.0, "mei"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_referenced_dialogues_and_cutscenes_exist() {
        for m in MISSIONS {
            for o in m.objectives {
                for t in o.on_start.iter().chain(o.on_done.iter()) {
                    match t {
                        Trig::Dialogue(d) => assert!(dialogue(d).is_some(), "missing dialogue {d}"),
                        Trig::Cutscene(c) => assert!(cutscene(c).is_some(), "missing cutscene {c}"),
                        Trig::Spawn(g) => assert!(crate::layout::group(g).is_some(), "missing group {g}"),
                        _ => {}
                    }
                }
                if let Obj::Defeat(g) = o.obj {
                    assert!(crate::layout::group(g).is_some(), "missing group {g}");
                }
            }
        }
        for n in NPCS {
            assert!(dialogue(n.5).is_some());
        }
    }
}
