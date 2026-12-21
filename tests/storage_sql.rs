//! Disposable MySQL and PostgreSQL storage integration tests.
use rcfp_core::storage::{
    Dataset, KeyDefinition, Metadata, Store,
    provider::{Provider, SqlPath},
    relational::Connection,
};
#[test]
fn transaction_unwind_and_savepoint_recovery() {
    for variable in ["RCFP_TEST_MYSQL_URL", "RCFP_TEST_POSTGRESQL_URL"] {
        let base = std::env::var(variable)
            .unwrap_or_else(|_| panic!("set {variable} to a disposable database server URL"));
        let name = format!(
            "rcfp_unwind_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut database_url = url::Url::parse(&base).unwrap();
        database_url.set_path(&format!("/{name}"));
        let store = Store::create(
            database_url.as_str(),
            None,
            &[KeyDefinition {
                key: "key1".into(),
                description: String::new(),
            }],
        )
        .unwrap();
        let d = Dataset {
            keys: vec!["first".into()],
            path: "s3://test/first.tif".into(),
        };
        store.insert(&d, None).unwrap();
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _: Result<(), String> = store.transaction(|s| {
                s.delete(&d.keys)?;
                panic!("injected unwind");
            });
        }));
        assert!(panic.is_err());
        assert!(store.dataset(&d.keys).unwrap().is_some());
        store
            .transaction(|s| {
                let failed: Result<(), String> = s.transaction(|nested| {
                    nested.delete(&d.keys)?;
                    Err("injected nested failure".into())
                });
                assert!(failed.is_err());
                assert!(s.dataset(&d.keys)?.is_some());
                s.insert(
                    &Dataset {
                        keys: vec!["second".into()],
                        path: "new".into(),
                    },
                    None,
                )
            })
            .unwrap();
        assert_eq!(store.datasets().unwrap().len(), 2);
        store.delete(&d.keys).unwrap();
        assert_eq!(store.datasets().unwrap().len(), 1);
    }
}

#[test]
fn older_catalogs_are_read_only() {
    for (variable, provider) in [
        ("RCFP_TEST_MYSQL_URL", Provider::Mysql),
        ("RCFP_TEST_POSTGRESQL_URL", Provider::Postgres),
    ] {
        let base = std::env::var(variable)
            .unwrap_or_else(|_| panic!("set {variable} to a disposable database server URL"));
        let name = format!(
            "rcfp_older_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut database_url = url::Url::parse(&base).unwrap();
        database_url.set_path(&format!("/{name}"));
        let url = database_url.as_str();
        let store = Store::create(
            url,
            None,
            &[KeyDefinition {
                key: "key1".into(),
                description: String::new(),
            }],
        )
        .unwrap();
        let stored = Dataset {
            keys: vec!["stored".into()],
            path: "gs://test/stored.tif".into(),
        };
        let bare = Dataset {
            keys: vec!["bare".into()],
            path: "gs://test/bare.tif".into(),
        };
        let metadata = Metadata {
            keys: Default::default(),
            bounds: [
                -122.41941234567,
                37.77491234567,
                -122.31941234567,
                37.87491234567,
            ],
            convex_hull: serde_json::json!({"type": "Polygon", "coordinates": []}),
            valid_percentage: 87.65432109876,
            range: [0.1, 16777217.0],
            mean: 1234.5678912345,
            stdev: 3.3333333333e-5,
            percentiles: (1..=99).map(f64::from).collect(),
            metadata: serde_json::json!({}),
        };
        store.insert(&stored, Some(&metadata)).unwrap();
        store.insert(&bare, None).unwrap();
        drop(store);
        // Terracotta 0.8 declared these columns FLOAT(8): PostgreSQL real, MySQL float.
        let mut raw = Connection::open(&SqlPath::parse(url, provider).unwrap(), None).unwrap();
        for column in [
            "bounds_north",
            "bounds_east",
            "bounds_south",
            "bounds_west",
            "valid_percentage",
            "min",
            "max",
            "mean",
            "stdev",
        ] {
            let column = provider.quote(column);
            raw.execute(
                &if provider == Provider::Mysql {
                    format!("ALTER TABLE metadata MODIFY {column} FLOAT")
                } else {
                    format!("ALTER TABLE metadata ALTER COLUMN {column} TYPE REAL")
                },
                &[],
            )
            .unwrap();
        }
        raw.execute("UPDATE terracotta SET version='0.8.4'", &[])
            .unwrap();
        let hint = "v0.8.4 catalogs are read-only until upgraded with `rcfp migrate`";
        for store in [
            Store::open_with(url, None, false).unwrap(),
            Store::open_with(url, None, true).unwrap(),
            Store::open_writable(url, None).unwrap(),
        ] {
            assert_eq!(store.db_version().unwrap(), "0.8.4");
            assert_eq!(store.datasets().unwrap().len(), 2);
            let read = store.metadata(&stored.keys).unwrap().unwrap();
            if provider == Provider::Postgres {
                // The values Terracotta 0.8.4 returns through psycopg2 for this row.
                assert_eq!(read.bounds, [-122.41941, 37.774914, -122.31941, 37.874912]);
                assert_eq!(read.range, [0.1, 16777216.0]);
                assert_eq!(read.mean, 1234.5679);
                assert_eq!(read.stdev, 3.3333334e-5);
                assert_eq!(read.valid_percentage, 87.65432);
            } else {
                assert_eq!(read.mean, metadata.mean as f32 as f64);
            }
            assert_eq!(
                store.metadata(&bare.keys).unwrap_err(),
                format!("Lazy loading requires a writable database: {hint}")
            );
            for error in [
                store.insert(&bare, Some(&metadata)).unwrap_err(),
                store.delete(&stored.keys).unwrap_err(),
                store.transaction(|_| Ok(())).unwrap_err(),
            ] {
                assert_eq!(error, format!("Database is not writable: {hint}"));
            }
        }
        let after = Store::open_with(url, None, true).unwrap();
        assert_eq!(after.db_version().unwrap(), "0.8.4");
        assert_eq!(after.datasets().unwrap().len(), 2);
        assert!(after.metadata_stored(&stored.keys).unwrap().is_some());
        assert!(after.metadata_stored(&bare.keys).unwrap().is_none());
        raw.execute("UPDATE terracotta SET version='0.7.5'", &[])
            .unwrap();
        for read_only in [false, true] {
            let error = Store::open_with(url, None, read_only).err().unwrap();
            assert!(error.starts_with("Version conflict"), "{error}");
        }
    }
}
