---
summary: Each check with its result on the base and on the patch, then the saved receipts with the revision each one checked.
args:
  screen: screen::Screen
---
<Stack id="evidence">
  <DataTable id="checks">
    <TableRow id="head">
      <TableHeader id="name">Check</TableHeader>
      <TableHeader id="base">Base</TableHeader>
      <TableHeader id="patch">Patch</TableHeader>
      <TableHeader id="result">Result</TableHeader>
    </TableRow>
    <Each of={screen.checks} as="check">
      <TableRow id="check" key={check.name}>
        <TableCell id="name">{check.name}</TableCell>
        <TableCell id="base">{check.base}</TableCell>
        <TableCell id="patch">{check.patch}</TableCell>
        <TableCell id="result">
          <Badge id="mark" tone={check.tone} tones="good=ok, bad=error, pending=warn, *=neutral">{check.result}</Badge>
        </TableCell>
      </TableRow>
    </Each>
  </DataTable>
  <FieldTable id="receipts" label="Checked revisions">
    <Each of={screen.receipts} as="receipt">
      <Inline id="receipt" key={receipt.revision}>
        <Paragraph id="revision">{receipt.revision} {receipt.digest}</Paragraph>
        <Badge id="result" tone={receipt.tone} tones="good=ok, bad=error, pending=warn, *=neutral">{receipt.result}</Badge>
      </Inline>
    </Each>
  </FieldTable>
</Stack>
