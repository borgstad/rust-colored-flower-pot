# Release notes

Use the package version in the documentation title and `rcfp --version` to
identify your installed release. The protocol identity is independently 0.10.1.
Published release notes describe changes relevant to application users and
operators. Match them to the wheel/bundle validation results for your release.

## 1.0.0rc2

This is the public preview for RCFP 1.0. Try the live explorer, serve your own
GeoTIFFs, or rehearse a Terracotta migration against a catalog copy.

- [Install a preview wheel](how-to/install.md) for CPython 3.12–3.14.
- [Make your first map](tutorials/first-map.md) with the bundled imagery, then
  [serve your own GeoTIFF](how-to/ingest.md#map-one-geotiff).
- [Try the Terracotta compatibility profile](how-to/upgrade-terracotta.md).
- [Report an issue](support-policy.md#report-a-problem) with the version and steps
  to reproduce it.

## Documented behavior

- Native serving, Python/WSGI, browser exploration, and Lambda event/runtime
  adapters share the Rust raster/storage core.
- Matching wheels bundle the native runtime. The compatibility facade is included
  in the ordinary install and selected explicitly before import or process launch.
- The Terracotta 0.10.1 profile preserves supported public workflows with RCFP
  package/import/command names. Native APIs have their own differences.
- Catalog format upgrades are explicit, with dry-run inspection. Terracotta 0.8
  and 0.9 catalogs are served read-only until upgraded. Profile changes do not
  migrate rasters or catalogs.
- Request sizes, worker/queue budgets, cache accounting, verified remote SQL TLS,
  and opt-in metrics have documented operational behavior.

Read [upgrade guidance](how-to/upgrade-terracotta.md),
[the supported-surface matrix](reference/support.md), and
[operational limits](reference/errors.md) before deploying a different artifact.
