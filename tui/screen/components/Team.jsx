---
summary: Each participant and what it does now.
args:
  screen: screen::Screen
---
<FieldTable id="team" label="Participants">
  <Each of={screen.participants} as="person">
    <Inline id="person" key={person.name}>
      <Paragraph id="name">{person.name}</Paragraph>
      <Badge id="doing" tone={person.tone} tones="good=ok, bad=error, pending=warn, heading=info, *=neutral">{person.doing}</Badge>
    </Inline>
  </Each>
</FieldTable>
