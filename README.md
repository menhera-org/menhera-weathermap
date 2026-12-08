# menhera-weathermap

## Config example

```toml
[profile.node-exporter]
prometheus-endpoint = "http://127.0.0.1:9090"
transmit-counter-name = "node_network_transmit_bytes_total"
receive-counter-name = "node_network_receive_bytes_total"
bit-factor = 8 # bytes
job = "node" # optional, defaults to None
device-label-name = "device"
instance-label-name = "instance"

[[weathermap]]
profile = "node-exporter"
title = "Backbone"
export-filename = "/srv/weathermap/backbone.svg" # optional SVG export
export-json = "/srv/weathermap/backbone.json" # optional

[[weathermap.color-scale]]
min = 0 #bps
color = "#aaa"

[[weathermap.color-scale]]
min = 1000000000
color = "#f00"

[weathermap.node.cr0511]
instance = "10.10.10.2:9100"
icon = "router" # l2sw, l3sw, router, l2cloud, l3cloud
x = 320
y = 160
size = 32 # icon width
label = "cr0511" # defaults to node name
label-position = "top" # top / bottom / left / right

[[weathermap.node.cr0511.link]]
name = "v551"
peer = "cr0411"
link = "10G" # 1G / 10G / 25G / 40G / 100G / 400G / 800G (controls stroke width)

[weathermap.node.cr0411]
instance = "10.10.10.1:9100"
icon = "router"
x = 160
y = 160

```

## Invocation

`menhera-weathermap <CONFIG>`

`menhera-weathermap --help|--version`

Set `export-filename` for SVG, `export-json` for JSON, or both to export the same traffic snapshot in both formats. Maps with neither path are skipped. Relative export paths are resolved from the working directory. The destination directory must already exist.

Declare each physical link once, under the node whose interface supplies the counters. `name` is the exact interface label value, and `peer` is the other node's TOML key. The profile's `instance-label-name` defaults to `instance`. A node's `instance` defaults to its TOML key and can be set to a scrape target such as `10.10.10.2:9100`.

The two arrows on each link point toward each other and meet halfway between the nodes. Each arrow shows a five-minute Prometheus `rate()` multiplied by `bit-factor`. The white-outlined rate labels run along the arrows and read left to right, or top to bottom on vertical arrows. Rates use SI prefixes and three significant digits, for example `124kbps`, `1.24Mbps`, or `12.4Gbps`. Link speed sets the stroke width. The color comes from the highest `min` threshold at or below the rate in bits per second, with light gray below the first threshold. Missing, ambiguous, and non-finite rates appear as dashed gray arrows. Hover over an arrow to see the interface, direction, and rate.

Node coordinates mark icon centers. Icons default to 32 units wide and labels default to the node key and bottom position. The SVG includes its icons and can be opened on its own.

The JSON export contains the map `title`, `nodes` keyed by node name, and a `links` array. Each node includes its icon type and label. Each link includes its `source` and `peer` node keys, interface `name`, and configured `speed`.

Each link's `tx` runs from source to peer and `rx` from peer to source. Each direction contains a `label` with the same rate shown in the SVG, rounded to three significant digits and formatted with an SI prefix where applicable, such as `1.24Mbps`. An unavailable rate has a `null` label. JSON omits exact bitrates, raw counter samples, colors, and SVG layout fields.

## License

`Apache-2.0 OR MPL-2.0`.
