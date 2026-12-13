# A reference instrument sender

How an instrument's own small program sends what it read to XL's instrument
door (spec 096). `send.py` reads one reading a line, `<value>` or
`<value> <moment>`, numbers each by its place in the input, and posts them
in batches:

```
POST /instrument/v1/readings
Authorization: Bearer xli_...
{"readings": [{"value": "7.01", "measuredAt": "2026-10-14T09:30:00+03:00", "sequence": "1"}]}
```

The answer says how many were kept and, by each one's place in the batch,
the id it was kept under or the code it was refused with. The codes are
those of the module that keeps the readings (the laboratory's
`lab_results.reading_out_of_range`, `lab_results.reading_in_the_future`, ...).
A moment left out is the moment it arrived. A reading with no sequence is
refused, and the same sequence on a channel is kept once.

The door is off unless the server runs with `XLARGE_INSTRUMENT_DOOR=on`, the
build mounts a module that takes readings (the community build alone has
none), and that module has opened the door for the channel's company. The key is
one channel's, made on its screen and shown once; it writes nothing else.
A channel may send 120 requests a minute.
