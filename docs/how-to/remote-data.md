# Use remote rasters and catalogs

The metadata store and raster storage are separate choices. A local SQLite catalog
can point to remote rasters. An S3-hosted catalog is a downloaded read-only SQLite
snapshot. MySQL and PostgreSQL provide writable central metadata stores.

## Remote raster registration

```python
import rcfp

store = rcfp.DataStore("remote-catalog.sqlite")
store.create(["scene", "band"])
store.insert(["lagoon", "red"], "https://example.com/imagery/red.tif")
```

Replace the example URL with your accessible COG. Verify HTTP range requests and
GDAL-supported paths, masks, and overviews. Standard AWS credentials govern S3
catalog metadata access. Legacy `TC_RASTER_AWS_*` settings govern raster access.
Do not embed secrets in public examples or catalog URLs. Custom metadata S3
endpoints use `AWS_ENDPOINT_URL_S3`. The raster endpoint uses
`TC_RASTER_AWS_S3_ENDPOINT`.

Google Cloud Storage rasters use `gs://bucket/key` locations. GDAL reads them
with byte ranges through its `/vsigs/` handler. RCFP has no Google Cloud Storage
settings and handles no credentials for these locations. GDAL reads its options
from the process environment or from the `TC_GDAL_OPTIONS` JSON map. Prefer the
process environment, because any `TC_GDAL_OPTIONS` value sends every raster in
the process through GDAL instead of the native TIFF reader. The bundled
GDAL accepts these credential sources:

- `GOOGLE_APPLICATION_CREDENTIALS` naming a service account or authorized user
  JSON key file.
- HMAC keys in `GS_ACCESS_KEY_ID` and `GS_SECRET_ACCESS_KEY`.
- `GS_NO_SIGN_REQUEST=YES` for objects with public read access.
- The default service account of a Compute Engine instance when no other source
  is configured. Set `CPL_MACHINE_IS_GCE=YES` when GDAL cannot detect the
  instance, for example inside a container.

The [GDAL `/vsigs/` documentation](https://gdal.org/en/stable/user/virtual_file_systems.html#vsigs-google-cloud-storage-files)
lists the full lookup order and further options, such as `GS_USER_PROJECT` for
requester pays buckets. Google Cloud Storage locations always read through GDAL,
not the native TIFF range reader. `gs://` support covers raster paths
registered in a catalog. STAC discovery still rejects `gs://` asset hrefs.

## Publish a read-only S3 snapshot

Compute all metadata in a writable catalog first and upload an engine-consistent
SQLite backup to the chosen bucket. Register raster paths that the deployment
can reach. Set `TC_DRIVER_PATH=s3://your-bucket/catalog.sqlite` and test discovery
and imagery. Inserts, deletes, and schema upgrades are rejected on remote
snapshots. Missing metadata cannot be lazily written there.

`REMOTE_DB_CACHE_TTL` controls snapshot refresh. Native HTTP refreshes between
requests. The compatibility connection context pins a generation and refreshes
on reconnect. A failed refresh preserves the earlier file but reports an error.
It is not a silent stale-success policy. See [catalog reference](../reference/catalogs.md).

## Connect to SQL metadata

Select the provider explicitly when needed:

```python
import os
import rcfp

store = rcfp.DataStore(os.environ["CATALOG_URL"], provider="postgresql")
```

Use a verified TLS connection. PostgreSQL defaults to certificate/hostname
verification and supports `sslmode=verify-full` and an optional `sslrootcert`.
Plaintext `sslmode=disable` is permitted only with a literal loopback IP for local
engines. Remote MySQL also uses verified TLS. Test server certificates, URL
escaping, supported URL options, and credential rotation in your environment.
SQL provider tests are separate from SQLite checks. Obtain passwords through the
supported settings/secret mechanism rather than putting them in documentation.
