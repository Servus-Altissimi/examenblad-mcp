# examenblad-mcp

MCP server for [examenblad.nl](https://www.examenblad.nl), the official site about the Dutch central exams.

It gives an agent the exam timetable, the list of subjects, the allowed aids and the news for any exam year, straight from the site. For pupils, teachers and anyone building something around the exams.

This is an unofficial tool. It is not made or supported by the CvTE.

## Install

You need Rust 1.88 or newer.

```sh
cargo install --git https://github.com/Servus-Altissimi/examenblad-mcp
claude mcp add --scope user examenblad -- ~/.cargo/bin/examenblad-mcp
```

To have an agent set it up, point it at [`SETUP.md`](SETUP.md).

## Tools

| Tool | |
|---|---|
| `rooster` | The central exam timetable: period, date, subject, level and time |
| `vakken` | A level's subjects, and whether each has a central exam |
| `hulpmiddelen` | The allowed aids, with the official documents |
| `search` | Find pages by year, section, level and words in the URL |
| `page` | Read up to 10 pages: text, headings, links and documents |
| `status` | Whether the site answers |

The levels are `vwo`, `havo`, `vmbo-bb`, `vmbo-kb`, `vmbo-gl` and `vmbo-tl`. Without a year you get the current exam year, which starts in August.

`search` looks at page addresses from the site's sitemap. It does not search the text of the pages, because `robots.txt` asks bots to stay out of the site's own search.

Check anything that matters on examenblad.nl itself. Timetables change, and a new page layout can make this miss something.

## How it reads the site

- It fetches only what a call asks for, one page at a time, 400 ms apart, with no retries.
- It refuses the paths `robots.txt` disallows, and every address outside examenblad.nl.
- Its `User-Agent` says `examenblad-mcp`, the version and a link to this repository.

`EXAMENBLAD_BASE_URL` points it at another host, for testing.

## Development

```sh
cargo test                              # offline, against saved page layouts
cargo test --test live -- --ignored     # against the real site
```
