// Labels, one to a page, sized for a label printer: the code large, its QR
// code beside it, and a few small lines under the code.
//
// Everything arrives as data. The QR code is drawn by the platform as SVG and
// handed over as bytes; this file decides only where it sits and how big it
// is. A page that is a label roll is 50 × 30 mm, which is what the common
// desktop label printers take.

#import sys: inputs

#set page(width: 50mm, height: 30mm, margin: 2mm)
#set text(size: 6pt)

#for (index, label) in inputs.labels.enumerate() [
  #if index > 0 [#pagebreak()]
  #grid(
    columns: (24mm, 1fr),
    column-gutter: 2mm,
    align: (left + horizon, left + horizon),
    if label.qr != none { image(bytes(label.qr), format: "svg", width: 24mm) },
    // Clipped rather than spilling onto a second label: a long description is
    // cut at the edge of the sticker, the way a pen would run out of room.
    block(height: 24mm, clip: true)[
      #text(size: 10pt, weight: "bold", label.code)
      #for entry in label.lines [
        #v(0.8mm, weak: true)
        #entry
      ]
    ],
  )
]

#if inputs.labels.len() == 0 [—]
