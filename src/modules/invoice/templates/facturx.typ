// A Factur-X page (spec 191). The picture is the invoice; the CII file
// rides with it. Measured on typst 0.15.1: `pdf.attach` (formerly
// `pdf.embed`) names the embedded file, and the relationship is written
// only when the export is PDF/A-3.

#import sys: inputs

#set document(
  title: inputs.title,
  author: (inputs.seller,),
  date: datetime(year: inputs.year, month: inputs.month, day: inputs.day),
)
#set text(lang: "en")
#set page(paper: "a4", margin: 1.8cm)

#pdf.attach(
  "factur-x.xml",
  inputs.xml,
  relationship: "alternative",
  mime-type: "text/xml",
  description: "Factur-X EN 16931 invoice",
)

#inputs.title

#inputs.seller

#inputs.buyer

#inputs.number

#inputs.total
