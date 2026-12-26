# Deployment

A typical setup: Shairport Sync on the AirPlay receiver, and Mosquitto, nginx and this service on an always-on machine. The examples use `receiver` and `hub.example.com` as placeholder names, and the default topics `shairport` and `shairport-sync-mqtt-client`.

## Shairport Sync

Upstream releases don't publish the status and statistics topics yet. Either of two builds does, and the service detects which one runs:

| Build | Statistics | Topics |
| --- | --- | --- |
| [Counters](https://github.com/hgonzale/shairport-sync/pull/1) | everything on the page | [MQTT-RECEIVER.md](MQTT-RECEIVER.md) |
| [Summary](https://github.com/hgonzale/shairport-sync/pull/3) | the main ones ([usage.md](usage.md#figures)) | [MQTT-SUMMARY.md](MQTT-SUMMARY.md) |

One `/etc/shairport-sync.conf` works for both:

```
metadata =
{
	enabled = "yes";
	include_cover_art = "yes";   // only for publish_cover
	bitrate_stats_interval = 2.0; // summary build: required, off by default
};

mqtt =
{
	enabled = "yes";
	hostname = "hub.example.com";
//	username = "receiver";      // only with Mosquitto accounts
//	password = "...";
	topic = "shairport";         // = player.topic here
	publish_parsed = "yes";      // title, artist, album, volume, playing
	publish_raw = "yes";         // summary build: audio formats and input bitrate
	publish_retain = "yes";      // required
	publish_cover = "yes";       // optional: cover art on the page
	enable_remote = "yes";       // transport controls
	stats_interval = 2.0;        // counters build: optional
};
```

To compare the builds, keep both intervals the same, and swap the player at any time. The page follows within 3 s of the new one connecting, and starts a new plot.

## Mosquitto

The receiver reaches the broker over the network, so Mosquitto needs a network listener. Since Mosquitto 2.0, a network listener refuses clients without an account unless you allow anonymous access. Retained state must survive a broker restart: Debian's `/etc/mosquitto/mosquitto.conf` already sets `persistence true`. Keep it.

Pick how much to lock it down:

| Setup | Use when | Leaves open |
| --- | --- | --- |
| Anonymous | you trust every device on the LAN | any device can read and publish anything |
| Accounts | some devices on the LAN aren't trusted | any logged-in client can publish anywhere |
| Accounts + ACL | other apps with their own accounts share the broker | nothing outside each client's own topics |

None of them encrypts traffic: anyone who can sniff the LAN sees messages and passwords. That needs TLS, which this service doesn't support.

### Anonymous

In `/etc/mosquitto/conf.d/local.conf`:

```
listener 1883
allow_anonymous true
```

### Accounts

Instead of `allow_anonymous true`:

```
password_file /etc/mosquitto/passwd
```

Create each account with `sudo mosquitto_passwd /etc/mosquitto/passwd <user>` (add `-c` the first time to create the file), then restart Mosquitto. Set the matching `username`/`password` in Shairport Sync, and give this service its password as in [install.md](install.md#4-broker-account).

### ACL

Without an ACL, any logged-in client can publish anywhere, for example a fake retained `shairport/status` or a remote command. To limit each client to its own topics, also add:

```
acl_file /etc/mosquitto/acl
```

`/etc/mosquitto/acl`, one user per client:

```
user receiver
topic readwrite shairport/#

user shairport-sync-mqtt-client
topic read shairport/#
topic write shairport/remote
topic readwrite shairport-sync-mqtt-client/#
```

Then restart Mosquitto. Once an ACL exists, every other app on the broker needs its own entries too.

## nginx

Proxy the page from an existing TLS server block. The SSE stream must not be buffered:

```nginx
location /airplay/ {
    proxy_pass http://127.0.0.1:8497;
}

location = /airplay/sse {
    proxy_pass http://127.0.0.1:8497;
    proxy_http_version 1.1;
    proxy_set_header Connection "";
    proxy_buffering off;
    proxy_cache off;
    proxy_read_timeout 1h;
}
```

The app has no authentication. Restrict access in nginx (`allow`/`deny` for your LAN, or `auth_basic`).
