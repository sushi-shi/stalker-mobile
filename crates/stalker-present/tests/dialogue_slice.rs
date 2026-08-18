use stalker_content::{ContentDatabase, DialogueId};
use stalker_engine::{GameConfig, GameEvent, GameSession, InputCommand};
use stalker_present::Presentation;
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
    assert_eq!(snapshot.inventory, vec![101]);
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
