# claude/docs-site-llms-sitemap-404

## What changed

- The docs site has `llms.txt`, `sitemap.xml` and its own `404.html`, all written by `scripts/docs/site.py`.

## Tests

- `scripts/docs/a11y/a11y.test.mjs`: a missing deep address gets the 404 page with its style and working links;
  `llms.txt` and `sitemap.xml` name every page. The 404 page is also in the axe runs.
