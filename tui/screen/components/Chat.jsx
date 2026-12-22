---
summary: The conversation in reading order and the line the person types.
args:
  screen: screen::Screen
---
<Stack id="chat">
  <Each of={screen.messages} as="message" keyBy="index">
    <Stack id="message">
      <Label id="from">{message.from}</Label>
      <Paragraph id="text">{message.text}</Paragraph>
    </Stack>
  </Each>
  <If test={screen.editing}>
    <TextField id="input" name="draft" label="Your message" required={false} initial={screen.draft}>Ask about the patch or the tests.</TextField>
  </If>
</Stack>
