use stalker_content::{ContentDatabase, DialogueId};
use stalker_engine::{GameConfig, GameEvent, GameSession, InputCommand, PlayMode};
use stalker_present::{
    hud::DialogueChromeState,
    screens::{ChromeAction, ChromeInput, ChromeScreen, PlayChrome},
    Presentation,
};
use std::{fs, path::PathBuf, sync::Arc};

#[test]
fn dialogue_choice_flows_from_input_to_campaign_save_and_render_snapshot() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let mut content = ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap();
    let source = r#"
        dialogue botanik-slice {
          phase 0 {
            node start {
              say botanik botanik-greeting;
              choice botanik-accept -> accepted;
              choice botanik-leave -> left;
            }
            node accepted {
              do set_flag accepted-botanik-task;
              do give_item field-first-aid-kit 1;
              say botanik botanik-thanks;
              end;
            }
            node left { end; }
          }
        }
    "#;
    let dialogue = content.install_dialogue_source(source, None).unwrap();
    let mut game = GameSession::new(Arc::new(content), GameConfig::default()).unwrap();
    game.start_dialogue(&dialogue, 0).unwrap();

    let before = Presentation::extract_game(&game.snapshot());
    assert_eq!(before.text.len(), 3);

    let events = game
        .advance(1_000, [InputCommand::DialogueChoice { index: 0 }])
        .unwrap();
    assert_eq!(events.game, [GameEvent::DialogueAdvanced { choice: 0 }]);
    let snapshot = game.snapshot();
    assert!(snapshot.flags.contains("accepted-botanik-task"));
    // The one owner is the ordered carried slots; the grant lands at the
    // tail because the recovered `addInventoryItem` appends.
    assert_eq!(snapshot.inventory, vec![stalker_engine::items::ItemId(101)]);
    assert!(snapshot.active_dialogue.as_ref().unwrap().finished);
    assert_eq!(Presentation::extract_game(&snapshot).text.len(), 1);

    let save = game.save();
    let encoded = save.to_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&encoded).contains("schema"));
    game.restore(stalker_engine::SaveGame::from_bytes(&encoded).unwrap())
        .unwrap();
    assert_eq!(
        game.dialogue_view().unwrap().unwrap().dialogue,
        DialogueId::new("botanik-slice").unwrap()
    );
}

#[test]
fn final_dialogue_confirmation_returns_the_loaded_game_to_play() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let mut content = ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap();
    let dialogue = content
        .install_dialogue_source(
            r#"
                dialogue terminal-slice {
                  phase 0 {
                    node start {
                      say whistler dialogue-line-162;
                      choice dialogue-line-162 -> last;
                    }
                    node last {
                      say whistler dialogue-line-162;
                      end;
                    }
                  }
                }
            "#,
            None,
        )
        .unwrap();
    let mut game = GameSession::new(Arc::new(content), GameConfig::default()).unwrap();
    game.load_level(&stalker_content::LevelId::new("levels/l0").unwrap())
        .unwrap();
    game.start_dialogue(&dialogue, 0).unwrap();
    // `start_dialogue` is also a dialogue-tooling entry point and therefore
    // does not change the world mode itself. A recovered entity interaction
    // has already done so before calling it; restore that exact mounted state.
    let mut mounted = game.save();
    mounted.snapshot.gameplay.as_mut().unwrap().mode = PlayMode::Dialogue;
    game.restore(mounted).unwrap();

    game.advance(1_000, [InputCommand::DialogueChoice { index: 0 }])
        .unwrap();
    let terminal = game.snapshot();
    assert!(terminal.active_dialogue.as_ref().unwrap().finished);
    assert_eq!(terminal.gameplay.as_ref().unwrap().mode, PlayMode::Dialogue);

    let mut flow = PlayChrome::new();
    flow.screen = ChromeScreen::Playing;
    let mut chrome_dialogue = DialogueChromeState::default();
    let actions = flow.handle_input(
        ChromeInput::Fire,
        Some(&terminal),
        None,
        &mut chrome_dialogue,
        1_000,
    );
    let [ChromeAction::Engine(command)] = actions.as_slice() else {
        panic!("the terminal Next press did not reach the engine: {actions:?}");
    };
    game.advance(1_016, [command.clone()]).unwrap();
    let resumed = game.snapshot();
    assert!(resumed.active_dialogue.is_none());
    assert_eq!(resumed.gameplay.as_ref().unwrap().mode, PlayMode::Playing);
}
