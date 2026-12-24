"""Shared offline scenario from the M08 real-host tests, using NEE MCP fixtures."""
import json
from pathlib import Path
import time
from contextlib import contextmanager
import subprocess
import threading

from maestro import send

from context_cases import BASE, EXTRA, sample
from startup import HANDSHAKE


def exercise_tools(call, core, reject_write, result, namespace, stage):
    ticks=time.perf_counter
    fixture=json.loads((Path(__file__).resolve().parents[1]/"tests/fixtures/nee-mcp.json").read_bytes())
    assert HANDSHAKE[0]["params"]["protocolVersion"]=="2025-11-25"
    review_sample=call("review",fixture["requests"][3]["params"]["arguments"])
    assert review_sample["execution"] is False and len(review_sample["ranked"])==3
    assert call("evaluate",{})
    direct=dict(id=stage+"-read",revision="r1",intent="inspect")
    review=dict(id=stage+"-review",revision="r1",intent="review",paths=["cart.py"],limits={"millis":60000})
    latency=[]
    for _ in range(30):
        t0=ticks()
        plan=call("plan",direct)
        latency.append(round((ticks()-t0)*1000,3))
    result["connected_plan_ms"]=latency
    assert plan["reason"]=="direct" and len(plan["steps"])==1
    roles=[s["role"] for s in call("plan",review)["steps"]]
    assert roles==["planner","executor","security_reviewer","verifier","reviewer"]
    result["review_roles"]=roles
    for task,n in [(direct,1),(review,5)]:
        sim=call("simulate",task)
        assert sim["state"]=="completed" and sim["simulated"] and not sim["persisted"]
        usage=sim["snapshot"]["usage"]
        assert usage["steps"]==n and usage["agent_calls"]==0
    assert call("simulate",dict(review,intent="publish"))["state"]!="completed"
    snippets=sample("cart price",{**BASE,**EXTRA},list(EXTRA))
    selected=call("context",snippets)
    content=json.loads(selected["context"])
    assert content["messages"]==snippets["messages"] and len(content["evidence"])<len(snippets["files"])
    assert not any(v is not None for v in selected["provider_usage"].values())
    result["usage"]=None
    query=dict(op="scan",query="cart price")
    assert call("repo",query)["files"][0]["path"]=="cart.py"
    assert call("repo",query)["cache"]["hits"]>0
    result["repo_cache"]=True

    memory=["memory","--memory-host",namespace]
    note=dict(op="add",kind="fact",text="Synthetic "+stage+" scope check",session=stage,days=1)
    # Explicit synthetic fixture consent only. No prompt, history or actual user note.
    preview=core(memory,note)
    assert preview["status"]=="approval_required"
    approved=[*memory,"--approve",preview["approval"]]
    core(approved,dict(note,text="different"),True)
    assert not call("memory",{"op":"read"})["data"]["notes"]
    reject_write(note)
    assert not call("memory",{"op":"read"})["data"]["notes"]
    core(approved,note)
    core(approved,note,True)
    notes=call("memory",{"op":"read"})["data"]["notes"]
    assert len(notes)==1 and note["text"] in str(notes)
    result["memory"]=dict(changed_rejected=True,replay_rejected=True,read_after_approval=True,mcp_write_denied=True)
    paused=core(["simulate","--checkpoint","--one-wave"],review)
    assert paused["state"]=="paused"
    core(["resume"],dict(review,revision="r2"),True)
    done=core(["resume"],review)
    assert done["persisted"] and done["state"]=="completed"
    assert done==core(["resume"],review)
    assert done["snapshot"]["usage"]["steps"]==5
    result["resume"]="completed_once"


@contextmanager
def connected(server, root, env, report):
    """Use exactly the installed configuration, independently of any client login."""
    with subprocess.Popen([server["command"],*server["args"]],cwd=root,env=env,stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,stderr=subprocess.PIPE) as child:
        timer=threading.Timer(90,child.kill)
        timer.start()
        try:
            assert send(child,HANDSHAKE[0])["protocolVersion"]=="2025-11-25"
            send(child,HANDSHAKE[1])
            tools=send(child,HANDSHAKE[2])["tools"]
            expected={"nisaba_"+k for k in ("plan","simulate","memory","repo","review","context","evaluate","doctor")}
            assert len(tools)==8 and {t["name"] for t in tools}==expected
            report["direct_stdio"]=sorted(expected)
            def call(tool,data,deny=False):
                req=dict(jsonrpc="2.0",id=3,method="tools/call",params=dict(name="nisaba_"+tool,arguments=data))
                reply=send(child,req)
                assert bool(reply.get("isError"))==deny,tool
                if not deny:
                    return json.loads(reply["content"][0]["text"])
            yield call,child
            child.stdin.close()
            assert child.wait(5)==0 and not child.stdout.read() and not child.stderr.read()
        finally:
            timer.cancel()


def check_stdio(server, root, env, report, core, namespace, shared, capability, stage):
    with connected(server,root,env,report) as (call,_):
        d=call("doctor",{})
        assert d["ready"] and not d["network"] and not d["telemetry"]
        assert d["capabilities"][capability]=="unsupported"
        report["embedded_dispatch"]="unsupported"
        exercise_tools(call,core,lambda note:call("memory",note,True),report,namespace,stage)
        other=root.parent/"separate"
        other.mkdir()
        read={"op":"read"}
        assert not core(["memory","--memory-host",namespace],read,project=other)["data"]["notes"]
        assert bool(core(["memory","--memory-host","codex-local"],read)["data"]["notes"])==shared
        report["scope_verified"]=True
