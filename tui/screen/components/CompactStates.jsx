---
summary: The example states of the compact coding screen, one tab per state.
args:
  screens: List<screen::Screen>
---
<AppShell id="app">
  <PageHeader id="header">
    <Brand id="title">Coding agent</Brand>
    <TextLink id="full" href="index.html">Full layout</TextLink>
  </PageHeader>
  <PageMain id="main">
    <SegmentedTabs id="states" label="Example states">
      <Each of={screens} as="screen">
        <Tab id="state" key={screen.name} label={screen.name}>
          <CompactScreen screen={screen} />
        </Tab>
      </Each>
    </SegmentedTabs>
  </PageMain>
</AppShell>
