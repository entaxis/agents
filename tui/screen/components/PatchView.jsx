---
summary: The changed line before and after, or the source line while there is no patch.
args:
  screen: screen::Screen
---
<Stack id="patch">
  <If test={screen.after != ""}>
    <Stack id="change">
      <Label id="old">{screen.file}, before</Label>
      <Code id="before" language="go">{screen.before}</Code>
      <Label id="new">{screen.file}, after</Label>
      <Code id="after" language="go">{screen.after}</Code>
    </Stack>
    <Else>
      <Stack id="source">
        <Label id="file">{screen.file}</Label>
        <Code id="line" language="go">{screen.before}</Code>
      </Stack>
    </Else>
  </If>
  <Paragraph id="note">{screen.note}</Paragraph>
</Stack>
