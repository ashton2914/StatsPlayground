use crate::error::AppError;
use crate::models::data_link::*;
use crate::models::project_persistence::*;
use crate::models::table::{CreateTableFromRowsRequest, DatasetMeta};
use crate::services::{project_catalog::ProjectCatalog, project_database::ProjectDatabase};
use serde_json::json;

fn context(db: &ProjectDatabase, id: &str) -> ProjectWriteContext {
    ProjectWriteContext {
        operation_id: id.into(),
        expected_project_id: db.header().unwrap().project_id,
        expected_epoch: db.epoch(),
        expected_revision: db.committed_revision().unwrap(),
        request_digest: String::new(),
        document_revisions: vec![],
        dataset_generations: vec![],
    }
}

fn table(
    engine: &crate::engine::duckdb_engine::DuckDbEngine,
    id: &str,
    column: &str,
) -> Result<DatasetMeta, AppError> {
    engine.create_table_from_rows_in_transaction(
        id,
        &CreateTableFromRowsRequest {
            name: id.into(),
            column_names: vec![column.into()],
            column_types: vec!["INTEGER".into()],
            rows: vec![vec![json!(if id == "stable" { 7 } else { 42 })]],
        },
    )
}

fn fixture() -> (tempfile::TempDir, ProjectDatabase, SavedDataLink) {
    let dir = tempfile::tempdir().unwrap();
    let db = ProjectDatabase::create(&dir.path().join("refresh.spprj"), false).unwrap();
    let link: SavedDataLink = serde_json::from_value(json!({
        "version":1,"name":"Saved","username":"reader","importedGeneration":0,
        "sourceDraftId":"da011230-72de-4554-8127-ae3508cbbc05",
        "definition":{"connector":"postgresql","host":"no-source.invalid","port":1,
        "database":"fixture","authenticationType":"usernamePassword","tlsMode":"disabled","connectTimeoutSeconds":1},
        "object":{"catalog":null,"schema":"public","name":"source","objectType":"table"}
    })).unwrap();
    db.commit_with_effects(&context(&db, "seed"), &"seed", |engine| {
        let meta = table(engine, "stable", "value")?;
        let catalog = ProjectCatalog::new(engine);
        catalog.publish_new_table(&meta, "")?;
        catalog.apply_patch(&ProjectRecordPatch {
            settings: vec![ProjectSettingWrite {
                key: "datalink:stable".into(),
                expected_revision: None,
                value: serde_json::to_value(&link).unwrap(),
            }],
            ..Default::default()
        })?;
        Ok(crate::services::project_transaction::CommitEffects {
            value: (),
            dataset_ids: vec![meta.id],
            document_ids: vec![],
            setting_ids: vec!["datalink:stable".into()],
        })
    })
    .unwrap();
    (dir, db, link)
}

fn request(db: &ProjectDatabase) -> DataLinkRefreshRequest {
    DataLinkRefreshRequest {
        table_id: "stable".into(),
        expected_project_revision: db.committed_revision().unwrap(),
        expected_link_revision: 1,
        expected_generation: 0,
        replace_modified: false,
    }
}

fn value(db: &ProjectDatabase) -> i64 {
    use crate::engine::duckdb_engine::DuckDbEngine;
    db.with_engine(|engine| {
        Ok(engine.conn().query_row(
            &format!(
                "SELECT value FROM {}",
                DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("stable"))
            ),
            [],
            |row| row.get::<_, i64>(0),
        )?)
    })
    .unwrap()
}

#[test]
fn data_link_refresh_is_atomic_stable_and_receipt_replay_does_not_read_source() {
    let (_dir, db, link) = fixture();
    assert!(link.last_successful_refresh_at.is_none());
    let before = db
        .with_engine(|e| e.get_archive_column_plans("stable"))
        .unwrap();
    let ctx = context(&db, "refresh");
    let req = request(&db);
    let commit = db
        .refresh_data_link_with_source(
            &ctx,
            &req,
            || false,
            || Ok(()),
            |engine, _| Ok((table(engine, "staged", "value")?, 1)),
        )
        .unwrap();
    assert_eq!(commit.value.status, "refreshed");
    assert_eq!(value(&db), 42);
    assert_eq!(commit.changed_dataset_generations[0].id, "stable");
    let saved = db
        .with_engine(|e| ProjectCatalog::new(e).get_setting("datalink:stable"))
        .unwrap()
        .unwrap();
    assert_eq!(saved.0, 2);
    assert!(saved.1["lastSuccessfulRefreshAt"]
        .as_str()
        .unwrap()
        .ends_with('Z'));
    assert_eq!(saved.1["importedGeneration"], 1);
    let topology = db
        .with_engine(|engine| crate::services::project_topology::read_topology(engine, db.epoch()))
        .unwrap();
    let topology_link = &topology.data_links[0];
    assert_eq!(topology_link.source_draft_id, link.source_draft_id);
    assert_eq!(
        topology_link.last_successful_refresh_at,
        commit.value.last_successful_refresh_at
    );
    assert_eq!(
        db.with_engine(|e| e.get_archive_column_plans("stable"))
            .unwrap()[0]
            .column_id,
        before[0].column_id
    );
    let replay = db
        .refresh_data_link_with_source(
            &ctx,
            &req,
            || false,
            || Ok(()),
            |_, _| panic!("receipt replay must not access credentials/source"),
        )
        .unwrap();
    assert_eq!(
        serde_json::to_value(replay).unwrap(),
        serde_json::to_value(commit).unwrap()
    );
}

#[test]
fn data_link_refresh_schema_failure_and_publication_cancel_roll_back_ordinary_tables() {
    for mode in ["schema", "cancel", "source"] {
        let (_dir, db, _) = fixture();
        let before = db
            .with_engine(|e| ProjectCatalog::new(e).get_setting("datalink:stable"))
            .unwrap();
        let req = request(&db);
        let error = db
            .refresh_data_link_with_source(
                &context(&db, mode),
                &req,
                || false,
                || {
                    if mode == "cancel" {
                        Err(AppError::Cancelled("cancel".into()))
                    } else {
                        Ok(())
                    }
                },
                |engine, _| {
                    if mode == "source" {
                        return Err(AppError::Database("source failure".into()));
                    }
                    Ok((
                        table(
                            engine,
                            "staged",
                            if mode == "schema" {
                                "different"
                            } else {
                                "value"
                            },
                        )?,
                        1,
                    ))
                },
            )
            .unwrap_err();
        assert!(if mode == "schema" {
            error.to_string().contains("incompatible_schema")
        } else {
            true
        });
        assert_eq!(db.committed_revision().unwrap(), 1);
        assert_eq!(
            db.with_engine(|e| ProjectCatalog::new(e).get_setting("datalink:stable"))
                .unwrap(),
            before
        );
        assert_eq!(db.with_engine(|e| e.list_datasets()).unwrap().len(), 1);
        assert_eq!(
            db.with_engine(|e| e.get_dataset_generation("stable"))
                .unwrap(),
            0
        );
        assert_eq!(value(&db), 7);
    }
}

#[test]
fn data_link_refresh_failure_preserves_a_previous_success_and_definition_edits_cannot_forge_it()
{
    let (_dir, db, _) = fixture();
    db.refresh_data_link_with_source(
        &context(&db, "first"),
        &request(&db),
        || false,
        || Ok(()),
        |engine, _| Ok((table(engine, "staged", "value")?, 1)),
    )
    .unwrap();
    let previous = db.list_data_links(db.epoch()).unwrap().items.remove(0);
    let req = DataLinkRefreshRequest {
        expected_link_revision: 2,
        expected_generation: 1,
        ..request(&db)
    };
    assert!(db
        .refresh_data_link_with_source(
            &context(&db, "failed"),
            &req,
            || false,
            || Ok(()),
            |_, _| Err(AppError::Database("source failure".into()))
        )
        .is_err());
    assert_eq!(
        db.list_data_links(db.epoch()).unwrap().items[0].last_successful_refresh_at,
        previous.last_successful_refresh_at
    );
    let (_, mut link) = db
        .with_engine(|e| ProjectCatalog::new(e).get_setting("datalink:stable"))
        .unwrap()
        .unwrap();
    link["importedGeneration"] = json!(999);
    link["lastSuccessfulRefreshAt"] = json!("caller-forged");
    db.commit_with_effects(&context(&db, "definition"), &"definition", |engine| {
        ProjectCatalog::new(engine).apply_patch(&ProjectRecordPatch {
            settings: vec![ProjectSettingWrite {
                key: "datalink:stable".into(),
                expected_revision: Some(2),
                value: link,
            }],
            ..Default::default()
        })?;
        Ok(crate::services::project_transaction::CommitEffects {
            value: (),
            dataset_ids: vec![],
            document_ids: vec![],
            setting_ids: vec!["datalink:stable".into()],
        })
    })
    .unwrap();
    let current = db.list_data_links(db.epoch()).unwrap().items.remove(0);
    assert!(!current.locally_modified);
    assert_eq!(
        current.last_successful_refresh_at,
        previous.last_successful_refresh_at
    );
    assert_eq!(value(&db), 42);
}

#[test]
fn data_link_refresh_rejects_type_and_count_changes_before_replacement() {
    for (columns, types) in [
        (vec!["value"], vec!["DOUBLE"]),
        (vec!["value", "extra"], vec!["INTEGER", "INTEGER"]),
    ] {
        let (_dir, db, _) = fixture();
        let result = db.refresh_data_link_with_source(
            &context(&db, "schema"),
            &request(&db),
            || false,
            || Ok(()),
            |engine, _| {
                let staged = engine.create_table_from_rows_in_transaction(
                    "staged",
                    &CreateTableFromRowsRequest {
                        name: "staged".into(),
                        column_names: columns.iter().map(|s| s.to_string()).collect(),
                        column_types: types.iter().map(|s| s.to_string()).collect(),
                        rows: vec![],
                    },
                )?;
                Ok((staged, 0))
            },
        );
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("incompatible_schema"));
        assert_eq!(value(&db), 7);
        assert_eq!(db.committed_revision().unwrap(), 1);
    }
}

#[test]
fn data_link_refresh_guards_precede_credentials_and_source() {
    for mode in ["project", "link", "generation", "local", "cancel"] {
        let (_dir, db, _) = fixture();
        let mut req = request(&db);
        match mode {
            "project" => req.expected_project_revision = 0,
            "link" => req.expected_link_revision = 8,
            "generation" => req.expected_generation = 8,
            "local" => {
                db.with_engine(|e| e.bump_dataset_generation("stable"))
                    .unwrap();
                req.expected_generation = 1;
            }
            _ => {}
        }
        assert!(db
            .refresh_data_link_with_source(
                &context(&db, mode),
                &req,
                || mode == "cancel",
                || Ok(()),
                |_, _| panic!("invalid refresh must not access source")
            )
            .is_err());
    }
}
