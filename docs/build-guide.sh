#!/bin/sh
# kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
# Rebuild docs/kitbash-user-guide.pdf from docs/USER-GUIDE.md.
# Needs pandoc (Markdown -> HTML) and WeasyPrint (HTML -> PDF). The PDF gets a clickable table of contents with page
# numbers, PDF bookmarks for every heading, and page numbers (see guide.css).
set -eu
cd "$(dirname "$0")"
pandoc USER-GUIDE.md -s --toc --toc-depth=2 -c guide.css -o .kitbash-user-guide.html --metadata lang=en-US
weasyprint .kitbash-user-guide.html kitbash-user-guide.pdf
rm -f .kitbash-user-guide.html
echo "docs/kitbash-user-guide.pdf"
