---
summary: The task, the state of its run in a few words, and a question to answer or a refusal where there is one.
args:
  screen: screen::Screen
---
<Stack id="task-state">
  <Subheading id="task">{screen.task}</Subheading>
  <Toolbar id="bar">
    <Badge id="status" tone={screen.tone} tones="good=ok, bad=error, pending=warn, heading=info, *=neutral">{screen.status}</Badge>
    <If test={screen.detail != ""}>
      <Paragraph id="detail">{screen.detail}</Paragraph>
    </If>
    <Label id="run">Run {screen.run}, revision {screen.revision}</Label>
  </Toolbar>
  <If test={screen.question != ""}>
    <Card id="question">
      <Inline id="mark">
        <Badge id="label" tone="warn">Your answer</Badge>
      </Inline>
      <Paragraph id="text">{screen.question}</Paragraph>
    </Card>
  </If>
  <If test={screen.refusal != ""}>
    <Card id="refusal">
      <Inline id="mark">
        <Badge id="label" tone="error">Refused</Badge>
      </Inline>
      <Paragraph id="text">{screen.refusal}</Paragraph>
    </Card>
  </If>
</Stack>
