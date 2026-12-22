---
summary: The coding screen for a narrow width, its task and state, then one part at a time chosen by its name, and the available actions with their keys last.
args:
  screen: screen::Screen
---
<Stack id="screen">
  <TaskState screen={screen} />
  <Tabs id="parts" label="Parts">
    <Tab id="team" label="Team">
      <Team screen={screen} />
    </Tab>
    <Tab id="patch" label="Patch">
      <PatchView screen={screen} />
    </Tab>
    <Tab id="evidence" label="Tests">
      <Evidence screen={screen} />
    </Tab>
    <Tab id="chat" label="Chat">
      <Chat screen={screen} />
    </Tab>
  </Tabs>
  <Offers screen={screen} />
</Stack>
