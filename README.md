# menhera-weathermap

## Config example

```toml
[profile.node-exporter]
prometheus_endpoint = "http://127.0.0.1:9090"
transmit_counter_name = "node_network_transmit_bytes_total"
receive_counter_name = "node_network_receive_bytes_total"
bit_factor = 8 # bytes
job = "node" # optional, defaults to None
device_label_name = "device"



[[weathermap]]
profile = "node-exporter"
title = "Backbone"
export_filename = "/srv/weathermap/backbone.svg" # relative filename is okay

[[weathermap.color-scale]]
min = 0 #bps
color = "#aaa"

[[weathermap.color-scale]]
min = 1000000000
color = "#f00"

[weathermap.node.cr0511]
icon = "router" # l2sw, l3sw, router, l2cloud, l3cloud
x = 320
y = 160
size = 32 # icon width
label = "cr0511" # defaults to node name
label_position = "top" # top / bottom / left / right

[[weathermap.node.cr0511.link]]
name = "v551"
peer = "cr0411"
link = "10G" # 1G / 10G / 25G / 40G / 100G / 400G / 800G (controls stroke width)

[weathermap.node.cr0411]
icon = "router"
x = 160
y = 160

```

## Invocation

`menhera-weathermap <CONFIG>`

`menhera-weathermap --help|--version`

## License

`Apache-2.0 OR MPL-2.0`.
