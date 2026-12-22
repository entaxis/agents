---
summary: The coding screen, its task and state first, then what each participant does, the patch, the evidence and the chat side by side, and the available actions with their keys last.
args:
  screen: screen::Screen
---
<Stack id="screen">
  <TaskState screen={screen} />
  <PanelGrid id="work">
    <Stack id="change">
      <Panel id="team">
        <SectionHeading id="title" level={2}>Who does what</SectionHeading>
        <Team screen={screen} />
      </Panel>
      <Panel id="patch">
        <SectionHeading id="title" level={2}>Patch</SectionHeading>
        <PatchView screen={screen} />
      </Panel>
    </Stack>
    <Panel id="evidence">
      <SectionHeading id="title" level={2}>Tests</SectionHeading>
      <Evidence screen={screen} />
    </Panel>
    <Panel id="chat">
      <SectionHeading id="title" level={2}>Chat</SectionHeading>
      <Chat screen={screen} />
    </Panel>
  </PanelGrid>
  <Offers screen={screen} />
</Stack>
