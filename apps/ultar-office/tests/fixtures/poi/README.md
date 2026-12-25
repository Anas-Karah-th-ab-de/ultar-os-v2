# Files saved by Excel and Word

Test files of Apache POI (https://github.com/apache/poi, branch `trunk`, taken unchanged on 25.12.2026), for the tests in
`apps/ultar-office/tests/office_files.rs`. They are never shipped. Which program saved a file is what its own `docProps/app.xml`
says; the tests check that.

Apache POI, Copyright 2003-2026 The Apache Software Foundation. This product includes software developed at The Apache Software
Foundation (https://www.apache.org/). Licence: Apache License 2.0, text in `LICENSE-Apache-2.0.txt`.

| File | There | Saved by | What it has | SHA-256 |
|---|---|---|---|---|
| `WithThreeCharts.xlsx` | `test-data/spreadsheet/WithThreeCharts.xlsx` | Microsoft Excel 12.0000 | three charts, formulas | `629b69bd250d9b4e173eb2088eb80b656b7748b0287cd7b0df0c2dc22c6af7b0` |
| `StructuredReferences.xlsx` | `test-data/spreadsheet/StructuredReferences.xlsx` | Microsoft Excel 16.0300 | a table whose formulas name its columns | `a746e336176f8157c50a0a3b017c4633b7b1d546bd1b8af0f8165a48d1bacc56` |
| `right-to-left.xlsx` | `test-data/spreadsheet/right-to-left.xlsx` | Microsoft Excel Online 16.0300 | a sheet from right to left with an Arabic name, threaded comments | `419ef388b20501009a8c546f20ca0371abac168389b556ba47c52f48f0e7f3b0` |
| `61745.docx` | `test-data/document/61745.docx` | Microsoft Office Word 15.0000 | two charts with their workbooks | `ec54badce04b9fc3c4c327e31fbbd06c1bb556056df9cf04760db75c8913f8a2` |
| `checkboxes.docx` | `test-data/document/checkboxes.docx` | Microsoft Office Word 12.0000 | check boxes, a text box, a table, headers and footers | `06f1dc1370c772a020c6d5183c8b7c4fe30ad7a9fff108cb2f027128ddf5e209` |
| `VariousPictures.docx` | `test-data/document/VariousPictures.docx` | Microsoft Office Word 12.0000 | pictures as JPEG, PNG, WMF, EMF and PICT | `c1eecbca7de9f99e21c677e1d5b045eaa1d5a442eff4c82f0cbe9af93726a070` |
