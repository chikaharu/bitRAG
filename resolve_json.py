import sys

def resolve():
    with open('artifacts/bitrag/OODA_history.json', 'r') as f:
        lines = f.readlines()

    output = []
    in_head = False
    in_theirs = False
    
    # We want to keep HEAD's e176e-c03, change its next_cycle_id to e184-c01,
    # then append e184-c01 from theirs.
    
    # Actually, the user's instructions are very specific.
    # 1. Keep e176e-02's next_cycle_id = "e176e-c03" (already in HEAD)
    # 2. Keep the entire HEAD e176e-c03 cycle object as-is, BUT change its trailing "next_cycle_id" from whatever it is to "e184-c01".
    # 3. After e176e-c03's closing brace + comma, append the entire incoming e184-c01 cycle object (from the incoming side of the conflict) verbatim, with its trailing "next_cycle_id": null.
    # 4. Remove all conflict markers.
    
    theirs_e184 = []
    head_part = []
    
    head_lines = []
    theirs_lines = []
    
    state = "NORMAL"
    for line in lines:
        if line.startswith("<<<<<<<"):
            state = "HEAD"
            continue
        elif line.startswith("======="):
            state = "THEIRS"
            continue
        elif line.startswith(">>>>>>>"):
            state = "NORMAL"
            continue
            
        if state == "NORMAL":
            output.append(line)
        elif state == "HEAD":
            head_lines.append(line)
        elif state == "THEIRS":
            theirs_lines.append(line)

    # Now process head_lines and theirs_lines
    # HEAD has:
    #     "next_cycle_id": "e176e-c03"
    #   },
    #   {
    #     "cycle_id": "e176e-c03",
    #     ...
    #     "next_cycle_id": "e206-c01"
    #   },
    #   {
    #     "cycle_id": "e206-c01",
    #     ...
    #   }
    
    # We need to find where e176e-c03 ends and insert e184-c01 there, 
    # and update e176e-c03's next_cycle_id.
    
    new_head = []
    i = 0
    while i < len(head_lines):
        line = head_lines[i]
        if '"cycle_id": "e176e-c03"' in line:
            # Found e176e-c03. Now look for its next_cycle_id.
            new_head.append(line)
            i += 1
            while i < len(head_lines):
                l2 = head_lines[i]
                if '"next_cycle_id":' in l2:
                    new_head.append('    "next_cycle_id": "e184-c01"\n')
                    i += 1
                    break
                new_head.append(l2)
                i += 1
            # Now we should be at the end of e176e-c03's object
            while i < len(head_lines):
                l2 = head_lines[i]
                new_head.append(l2)
                i += 1
                if l2.strip() == "},":
                    # End of e176e-c03 object.
                    # Insert theirs_e184 here.
                    # We need to find e184-c01 in theirs_lines.
                    start_theirs = False
                    for tl in theirs_lines:
                        if '"cycle_id": "e184-c01"' in tl:
                            start_theirs = True
                        if start_theirs:
                            new_head.append(tl)
                    break
        else:
            new_head.append(line)
            i += 1
            
    # Combine everything
    # We need to be careful with the comma between objects.
    
    # Re-build output. 
    # The conflict started after line 835 (act: ... results_file: ... }).
    
    final_output = []
    state = "NORMAL"
    for line in lines:
        if line.startswith("<<<<<<<"):
            final_output.extend(new_head)
            state = "SKIP"
        elif line.startswith("======="):
            continue
        elif line.startswith(">>>>>>>"):
            state = "NORMAL"
            continue
        elif state == "NORMAL":
            final_output.append(line)
            
    with open('artifacts/bitrag/OODA_history.json', 'w') as f:
        f.writelines(final_output)

resolve()
