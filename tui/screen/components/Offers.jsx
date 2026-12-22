---
summary: The actions the person can take now, each with the key that takes it.
args:
  screen: screen::Screen
---
<Toolbar id="actions">
  <Each of={screen.offers} as="offer">
    <Inline id="offer" key={offer.key}>
      <Code id="key" language="text">{offer.stroke}</Code>
      <Paragraph id="label">{offer.label}</Paragraph>
    </Inline>
  </Each>
</Toolbar>
