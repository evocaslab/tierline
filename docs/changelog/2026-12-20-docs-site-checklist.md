# claude/docs-site-checklist

## What changed

- The docs site's first screen names the reader, the install command and a recorded run.
- Headings have links; pages have a share button, a link to the other EvoCASLab docs, footer links (licence, security
  policy, releases) and a link preview.
- The site has its own search over every page (no third-party request) and the EvoCASLab mark in the breadcrumb.
- The README lists what to install first and the `tierline --version` proof step.

## Tests

- `scripts/docs/a11y/a11y.test.mjs`: every page has a preview title and description, every heading has its link, and
  the share button copies the page's address.
