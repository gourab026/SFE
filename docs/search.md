# Searching

**Ctrl+K** searches Home and the mounted local drives by name. Under the field are three
menus, **Any type**, **Any time** and **Any size**; a search may use them without any text,
and then lists the newest files first.

## Asking in words

The field also reads requests such as `PDFs from last week over 10 MB` or
`report photos yesterday`. What it understood shows in the menus, and the words that are left
are looked for in names. Choosing something in a menu moves every typed filter into the
menus, so they can be changed one by one.

- A type on its own, such as `pdf` or `music`, stays a name search. It becomes a filter
  beside a date or a size, or from the menu.
- Words in quotation marks are always looked for in names: `"last week" notes`.
- "Last week" means the last 7 days, and "last month" the last 30.
- Dates compare the time a file last changed. Sizes leave folders out.
- `>10mb` and `<1gb` work in every language. Requests are read in the language SFE uses and
  in English.

Everything happens on this computer: the words come from the `search_words.*` entries of the
translation catalogs, read by `services::search::phrases`. A list separates its phrases with
`|`; `{n}` stands for a number and `{size}` for a size with its unit.

## Saved searches

**Save search** keeps the text and the filters. Saved searches are listed while the field is
empty; the cross beside one removes it. Dates stay relative, so a saved "last 7 days" always
counts from today. They are stored in `searches.toml` in SFE's configuration folder.
